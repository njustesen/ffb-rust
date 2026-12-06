use ffb_model::events::GameEvent;
use ffb_model::enums::{PassOutcome, PlayerState, Rules};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_kick_team_mate_fumble::ReportKickTeamMateFumble;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};
use crate::step::generator::bb2020::scatter_player::{ScatterPlayer, ScatterPlayerParams};

/// Dispatches the scatter-player sequence after a TTM throw.
///
/// Java start() logic:
///   if passResult==FUMBLE && isKickedPlayer:
///     addReport(ReportKickTeamMateFumble); NEXT_STEP; return
///
///   thrower = game.actingPlayer.player
///   throwerCoordinate = fieldModel.getPlayerCoordinate(thrower)
///   thrownPlayer = game.getPlayerById(thrownPlayerId)
///   scattersSingleDirection = thrownPlayer != null
///     && thrownPlayer.hasUsableSkillProperty(ttmScattersInSingleDirection, oldPlayerState)
///
///   throwScatter:
///     FUMBLE -> false; scattersSingleDirection=false
///     INACCURATE / ACCURATE:
///       if usingBullseye -> throwScatter=false; scattersSingleDirection=false
///       else -> throwScatter=true
///
///   push ScatterPlayer sequence (..., throwScatter, scattersSingleDirection, false, false)
///   publish USING_BULLSEYE=usingBullseye; IS_KICKED_PLAYER=isKickedPlayer; OLD_DEFENDER_STATE=oldPlayerState
///   NEXT_STEP
///
/// Unported utilities:
///   TODO: ScatterPlayer sequence generator (SequenceGenerator.ScatterPlayer.pushSequence)
///   TODO: thrownPlayer.hasUsableSkillProperty(ttmScattersInSingleDirection, oldPlayerState)
///   TODO: game.actingPlayer.getPlayer() / fieldModel.getPlayerCoordinate
///   TODO: ReportKickTeamMateFumble
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.ttm.StepDispatchScatterPlayer`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.ttm.StepDispatchScatterPlayer` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
pub struct StepDispatchScatterPlayer {
    /// Java: thrownPlayerId
    pub thrown_player_id: Option<String>,
    /// Java: thrownPlayerState
    pub thrown_player_state: Option<PlayerState>,
    /// Java: oldPlayerState
    pub old_player_state: Option<PlayerState>,
    /// Java: thrownPlayerHasBall (init false)
    pub thrown_player_has_ball: bool,
    /// Java: isKickedPlayer (init param IS_KICKED_PLAYER)
    pub is_kicked_player: bool,
    /// Java: usingBullseye
    pub using_bullseye: bool,
    /// Java: passResult (init FUMBLE)
    pub pass_result: PassOutcome,
}

impl StepDispatchScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_state: None,
            old_player_state: None,
            thrown_player_has_ball: false,
            is_kicked_player: false,
            using_bullseye: false,
            pass_result: PassOutcome::Fumble,
        }
    }
}

impl Default for StepDispatchScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepDispatchScatterPlayer {
    fn id(&self) -> StepId { StepId::DispatchScatterPlayer }

    /// Java bb2020.ttm.StepDispatchScatterPlayer `toJsonValue` (:131-140): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, PASS_RESULT (`mechanics.PassResult.name()`),
    /// IS_KICKED_PLAYER, OLD_DEFENDER_STATE (oldPlayerState).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("passResult".into(), step_json::pass_result(Some(self.pass_result), false));
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_player_state));
    }

    /// Java bb2020.ttm.StepDispatchScatterPlayer `initFrom` (:143-153): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, PASS_RESULT, IS_KICKED_PLAYER,
    /// OLD_DEFENDER_STATE. Rust's pass result has no null: an absent one keeps the value it has.
    /// usingBullseye is not in Java's JSON.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        if let Some(r) = pass_outcome_from_java(j.opt_str("passResult").as_deref()) {
            self.pass_result = r;
        }
        self.is_kicked_player = j.bool("isKickedPlayer");
        self.old_player_state = j.player_state("oldDefenderState");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::PassResultParam(v) => { self.pass_result = *v; true }
            StepParameter::IsKickedPlayer(v) => { self.is_kicked_player = *v; true }
            StepParameter::OldDefenderState(v) => { self.old_player_state = Some(*v); true }
            StepParameter::UsingBullseye(v) => { self.using_bullseye = *v; true }
            _ => false,
        }
    }
}

/// The inverse of `step_json::pass_result` (`mechanics.PassResult.name()`); SAVED_FUMBLE reads
/// as Rust's Fumble.
fn pass_outcome_from_java(name: Option<&str>) -> Option<PassOutcome> {
    match name? {
        "FUMBLE" | "SAVED_FUMBLE" => Some(PassOutcome::Fumble),
        "WILDLY_INACCURATE" => Some(PassOutcome::WildlyInaccurate),
        "INACCURATE" => Some(PassOutcome::Inaccurate),
        "ACCURATE" => Some(PassOutcome::Complete),
        _ => None,
    }
}

impl StepDispatchScatterPlayer {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: if passResult==FUMBLE && isKickedPlayer: report KickTeamMateFumble; NEXT_STEP
        if self.pass_result == PassOutcome::Fumble && self.is_kicked_player {
            // Java: getResult().addReport(new ReportKickTeamMateFumble());
            game.report_list.add(ReportKickTeamMateFumble::new());
            return StepOutcome::next().with_event(GameEvent::KickTeamMateFumble);
        }

        // Java: thrower = game.actingPlayer.getPlayer()
        // Java: throwerCoordinate = game.fieldModel.getPlayerCoordinate(thrower)
        let thrower_coordinate = game.acting_player.player_id.as_deref()
            .and_then(|id| game.field_model.player_coordinate(id));

        // Java: scattersSingleDirection = thrownPlayer != null
        //   && thrownPlayer.hasUsableSkillProperty(ttmScattersInSingleDirection, oldPlayerState)
        // hasUsableSkillProperty = hasSkillProperty && state.isStanding() && !state.isDistracted()
        // isDistracted() = isConfused() || isHypnotized() — NOT confused alone.
        // Java bb2020: `thrownPlayer != null && thrownPlayer.hasSkillProperty(
        // ttmScattersInSingleDirection)` -- the plain property test; the usable-in-this-state
        // test (standing and not distracted) is the bb2025 class's.
        let scatters_single_direction = self.thrown_player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION))
            .unwrap_or(false);

        // Java: throwScatter / scattersSingleDirection reset based on passResult
        // Java: FUMBLE → throwScatter=false, scattersSingleDirection=false
        // Java: INACCURATE/ACCURATE + bullseye → throwScatter=false, scattersSingleDirection=false
        // Java: INACCURATE/ACCURATE → throwScatter=true
        // Java bb2020 adds a third case the BB2025 twin does not have:
        //   WILDLY_INACCURATE -> throwScatter=false, deviate=true, scattersSingleDirection=false
        // BB2025's evaluatePass never produces WILDLY_INACCURATE (it returns FUMBLE instead), so
        // this arm is reachable only under BB2020 and BB2025's behaviour is untouched.
        let (throw_scatter, has_swoop, deviates) = match self.pass_result {
            PassOutcome::Fumble => (false, false, false),
            PassOutcome::WildlyInaccurate => (false, false, true),
            // Java bb2020 has no Bullseye here (a bb2025 skill).
            PassOutcome::Inaccurate | PassOutcome::Complete => (true, scatters_single_direction, false),
            _ => (false, false, false),
        };

        // Java bb2020: `new ScatterPlayer.SequenceParams(gs, thrownPlayerId, thrownPlayerState,
        //   thrownPlayerHasBall, throwerCoordinate, scattersSingleDirection, throwScatter, deviate,
        //   !oldPlayerState.hasTacklezones())` -- the last argument is CRASH_LANDING: a player
        // thrown without tackle zones crash-lands in an empty square. The bb2020 generator has no
        // STEADY_FOOTING step.
        let crash_landing = self.old_player_state.map(|s| !s.has_tacklezones()).unwrap_or(false);
        let seq = ScatterPlayer::build_sequence(&ScatterPlayerParams {
            thrown_player_id: self.thrown_player_id.clone(),
            thrown_player_state: self.thrown_player_state,
            thrown_player_has_ball: self.thrown_player_has_ball,
            thrown_player_coordinate: thrower_coordinate,
            throw_scatter,
            has_swoop,
            deviates,
            crash_landing,
        });

        // Java bb2025 StepDispatchScatterPlayer:129-131 publishes USING_BULLSEYE,
        // IS_KICKED_PLAYER and OLD_DEFENDER_STATE after pushing the scatter sequence.
        // Java bb2020 StepDispatchScatterPlayer publishes NOTHING (it only consumes
        // IS_KICKED_PLAYER in setParameter, which stops the delivery). Neither edition's
        // ScatterPlayer generator hands IS_KICKED_PLAYER to INIT_SCATTER_PLAYER either, so under
        // BB2020 that step's isKickedPlayer is *always false* — its `isKickedPlayer && throwScatter`
        // kickPlayer branch and its InjuryTypeKTMCrowd arm are unreachable in stock Java bb2020.
        // Rust published unconditionally, so a BB2020 kicked Snotling booted into the crowd took
        // the auto-KO KTMCrowd where Java rolled a CrowdPush injury (ogre bb2020 seed 73 i=231:
        // identical scatter dice 2,7,1 out of bounds, then Java 6+5=11 -> casualty d16 Badly Hurt
        // against Rust's dice-free knock-out).
        // Only the IS_KICKED_PLAYER publish is edition-gated here. USING_BULLSEYE is a BB2025
        // concept that is simply false under BB2020, and OLD_DEFENDER_STATE is published further
        // up the BB2020 chain in stock Java (StepInitThrowTeamMate) but only here in the shared
        // Rust chain, so suppressing either of those two loses state Java still has (measured:
        // suppressing all three regressed ogre bb2020 seeds 5 and 55).
        let mut outcome = StepOutcome::next()
            .push_seq(seq)
            .publish(StepParameter::UsingBullseye(self.using_bullseye));
        outcome.publish(StepParameter::OldDefenderState(
            self.old_player_state.unwrap_or(PlayerState(0)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 StepDispatchScatterPlayer.initFrom (:143-153) reads back what toJsonValue
    /// (:131-140) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let rules = Rules::Bb2020;
        let mut step = StepDispatchScatterPlayer::new();
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(ffb_model::enums::PS_STANDING));
        step.thrown_player_has_ball = true;
        step.pass_result = PassOutcome::Inaccurate;
        step.is_kicked_player = true;
        step.old_player_state = Some(PlayerState::new(ffb_model::enums::PS_PRONE));
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepDispatchScatterPlayer::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.pass_result, PassOutcome::Inaccurate);
        assert!(back.thrown_player_has_ball && back.is_kicked_player);
        assert_eq!(back.old_player_state, Some(PlayerState::new(ffb_model::enums::PS_PRONE)));
    }
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// Java bb2025 `StepDispatchScatterPlayer` publishes IS_KICKED_PLAYER (line 129) after
    /// pushing the scatter sequence; the Java bb2020 twin publishes NOTHING, and neither
    /// edition's `ScatterPlayer` generator lists IS_KICKED_PLAYER among INIT_SCATTER_PLAYER's
    /// parameters. So under BB2020 `StepInitScatterPlayer.isKickedPlayer` is always false and its
    /// InjuryTypeKTMCrowd / kickPlayer arms are unreachable, while under BB2025 it is true.
    #[test]
    fn is_kicked_player_reaches_init_scatter_only_in_bb2025() {
        for (rules, expect_publish) in [(Rules::Bb2020, false)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            let mut step = StepDispatchScatterPlayer::new();
            step.pass_result = PassOutcome::Complete;
            step.is_kicked_player = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let init = out.pushes[0].iter()
                .find(|s| s.step_id == StepId::InitScatterPlayer)
                .expect("the scatter sequence must be pushed");
            assert!(!init.params.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(_))),
                "neither Java ScatterPlayer generator passes IS_KICKED_PLAYER to INIT_SCATTER_PLAYER ({rules:?})");
            let published = out.published.iter()
                .any(|p| matches!(p, StepParameter::IsKickedPlayer(true)));
            assert_eq!(published, expect_publish,
                "only the bb2025 dispatch republishes IS_KICKED_PLAYER ({rules:?})");
        }
    }

    #[test]
    fn fumble_kicked_returns_next_step() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Fumble;
        step.is_kicked_player = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// BB2020's WILDLY_INACCURATE throw must hand the scatter sequence a DEVIATE and no
    /// throw-scatter (Java bb2020 StepDispatchScatterPlayer: `throwScatter=false, deviate=true`).
    /// The result is unreachable under BB2025, whose evaluatePass returns FUMBLE instead — so the
    /// FUMBLE arm must stay a plain drop, with no deviate.
    #[test]
    fn wildly_inaccurate_deviates_instead_of_throw_scattering() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::WildlyInaccurate;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let init = out.pushes[0].iter()
            .find(|s| s.step_id == StepId::InitScatterPlayer)
            .expect("the scatter sequence must still be pushed");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::PassDeviates(true))),
            "a wildly inaccurate throw must deviate");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::ThrowScatter(false))),
            "a wildly inaccurate throw must NOT throw-scatter");

        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Fumble;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let init = out.pushes[0].iter()
            .find(|s| s.step_id == StepId::InitScatterPlayer)
            .expect("a fumble still pushes the sequence");
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::PassDeviates(false))),
            "a fumble drops the player where it stands — it never deviates");
    }

    #[test]
    fn accurate_pass_pushes_scatter_player_sequence() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Complete;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitScatterPlayer);
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.ttm.StepDispatchScatterPlayer`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::DispatchScatterPlayer, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::ttm::step_dispatch_scatter_player::"));
    }

    /// Java bb2020: `thrownPlayer.hasSkillProperty(ttmScattersInSingleDirection)` -- the plain
    /// property, so a hypnotised Swoop player still swoops (bb2025 asks `hasUsableSkillProperty`
    /// and does not).
    #[test]
    fn a_hypnotised_swoop_player_still_scatters_in_a_single_direction() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{SkillId, PlayerState as PS};
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "swooper".into();
        p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Swoop, value: None });
        game.team_home.players.push(p);

        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Complete;
        step.thrown_player_id = Some("swooper".into());
        step.old_player_state = Some(PS::new(ffb_model::enums::PS_STANDING).change_hypnotized(true));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::Swoop);
    }

    /// Java bb2020: the ScatterPlayer sequence gets `CRASH_LANDING = !oldPlayerState
    /// .hasTacklezones()`, and the bb2020 generator has no STEADY_FOOTING step.
    #[test]
    fn crash_landing_is_set_for_a_player_thrown_without_tackle_zones() {
        use ffb_model::enums::PlayerState as PS;
        for (state, expect) in [
            (PS::new(ffb_model::enums::PS_STANDING), false),
            (PS::new(ffb_model::enums::PS_STANDING).change_hypnotized(true), true),
            (PS::new(ffb_model::enums::PS_PRONE), true),
        ] {
            let mut game = make_game();
            let mut step = StepDispatchScatterPlayer::new();
            step.pass_result = PassOutcome::Complete;
            step.old_player_state = Some(state);
            let out = step.start(&mut game, &mut GameRng::new(0));
            let seq = &out.pushes[0];
            let init = seq.iter().find(|s| s.step_id == StepId::InitScatterPlayer).unwrap();
            assert!(init.params.iter().any(|p| matches!(p, StepParameter::CrashLanding(v) if *v == expect)),
                "{state:?}");
            assert!(!seq.iter().any(|s| s.step_id == StepId::SteadyFooting));
        }
    }

    /// Java bb2020 has no Bullseye: an accurate throw always scatters.
    #[test]
    fn an_accurate_throw_scatters_whatever_using_bullseye_says() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Complete;
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let init = out.pushes[0].iter().find(|s| s.step_id == StepId::InitScatterPlayer).unwrap();
        assert!(init.params.iter().any(|p| matches!(p, StepParameter::ThrowScatter(true))));
    }

    #[test]
    fn standing_undistracted_swoop_player_scatters_single_direction() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{SkillId, PlayerState as PS};
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "swooper".into();
        p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Swoop, value: None });
        game.team_home.players.push(p);

        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Complete;
        step.thrown_player_id = Some("swooper".into());
        step.old_player_state = Some(PS::new(ffb_model::enums::PS_STANDING));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        // Standing, not distracted -> scatters_single_direction is true -> Swoop step leads the sequence.
        assert_eq!(out.pushes[0][0].step_id, StepId::Swoop);
    }

    #[test]
    fn fumble_non_kicked_pushes_scatter_player_sequence_no_throw_scatter() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Fumble;
        step.is_kicked_player = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitScatterPlayer);
    }

    #[test]
    fn bullseye_accurate_pass_no_throw_scatter() {
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Complete;
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
    }

    #[test]
    fn set_pass_result_accepted() {
        let mut step = StepDispatchScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::PassResultParam(PassOutcome::Complete)));
        assert_eq!(step.pass_result, PassOutcome::Complete);
    }

    #[test]
    fn set_using_bullseye_accepted() {
        let mut step = StepDispatchScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::UsingBullseye(true)));
        assert!(step.using_bullseye);
    }

    #[test]
    fn default_pass_result_is_fumble() {
        let step = StepDispatchScatterPlayer::default();
        assert_eq!(step.pass_result, PassOutcome::Fumble);
    }

    // ── report wiring ─────────────────────────────────────────────────────────

    #[test]
    fn fumble_kicked_player_adds_kick_team_mate_fumble_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Fumble;
        step.is_kicked_player = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::KICK_TEAM_MATE_FUMBLE),
            "KICK_TEAM_MATE_FUMBLE report must be added when kicked player fumbles");
    }

    #[test]
    fn non_kicked_fumble_does_not_add_kick_team_mate_fumble_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepDispatchScatterPlayer::new();
        step.pass_result = PassOutcome::Fumble;
        step.is_kicked_player = false;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::KICK_TEAM_MATE_FUMBLE),
            "KICK_TEAM_MATE_FUMBLE report must NOT be added for non-kicked fumble");
    }
}
