use ffb_model::events::GameEvent;
use ffb_model::enums::{PassOutcome, PlayerState, Rules};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::report::mixed::report_kick_team_mate_fumble::ReportKickTeamMateFumble;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepAction, StepId, StepParameter};
use crate::step::generator::bb2025::ScatterPlayer;
use crate::step::generator::bb2025::scatter_player::ScatterPlayerParams;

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
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.ttm.StepDispatchScatterPlayer`.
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

/// Java `mechanics.PassResult.name()` back to Rust's PassOutcome (inverse of
/// `step_json::pass_result`; Rust keeps no saved-fumble flag here, so SAVED_FUMBLE reads as Fumble).
fn pass_outcome_from_java(name: &str) -> Option<PassOutcome> {
    match name {
        "FUMBLE" | "SAVED_FUMBLE" => Some(PassOutcome::Fumble),
        "WILDLY_INACCURATE" => Some(PassOutcome::WildlyInaccurate),
        "INACCURATE" => Some(PassOutcome::Inaccurate),
        "ACCURATE" => Some(PassOutcome::Complete),
        other => PassOutcome::from_name(other),
    }
}

impl Step for StepDispatchScatterPlayer {
    fn id(&self) -> StepId { StepId::DispatchScatterPlayer }

    /// Java bb2025 `StepDispatchScatterPlayer.toJsonValue` (:136-146): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, PASS_RESULT (`PassResult.name()`),
    /// IS_KICKED_PLAYER, OLD_DEFENDER_STATE, USING_BULLSEYE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("passResult".into(), step_json::pass_result(Some(self.pass_result), false));
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_player_state));
        // Head (BULLSEYE_SCATTER_CHOICE, :136-146) no longer writes USING_BULLSEYE.
        if !ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
        {
            obj.insert("usingBullseye".into(), self.using_bullseye.into());
        }
    }

    /// Java bb2025 `StepDispatchScatterPlayer.initFrom` (:149-160). A null PASS_RESULT keeps the
    /// field's FUMBLE default (Rust's field is not optional).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        if let Some(r) = j.opt_str("passResult").as_deref().and_then(pass_outcome_from_java) {
            self.pass_result = r;
        }
        self.is_kicked_player = j.bool("isKickedPlayer");
        self.old_player_state = j.player_state("oldDefenderState");
        self.using_bullseye = j.bool("usingBullseye");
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
        let scatters_single_direction = self.thrown_player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::TTM_SCATTERS_IN_SINGLE_DIRECTION))
            .unwrap_or(false)
            && self.old_player_state
                .map(|s| s.is_standing() && !s.is_distracted())
                .unwrap_or(false);

        // Java: throwScatter / scattersSingleDirection reset based on passResult
        // Java: FUMBLE → throwScatter=false, scattersSingleDirection=false
        // Java: INACCURATE/ACCURATE + bullseye → throwScatter=false, scattersSingleDirection=false
        // Java: INACCURATE/ACCURATE → throwScatter=true
        // Java: default -> IllegalStateException("Unexpected pass result for ttm"). BB2025's
        // evaluatePass never produces WILDLY_INACCURATE; `deviate` is always false (line 126).
        // §U1.5 BULLSEYE_SCATTER_CHOICE (3d4a1f1db; head StepDispatchScatterPlayer.java:102-113):
        // no Bullseye landing on the target any more, INACCURATE / ACCURATE always scatter.
        let bullseye_choice = game.server_revision
            .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE);
        let (throw_scatter, has_swoop, deviates) = match self.pass_result {
            PassOutcome::Fumble => (false, false, false),
            PassOutcome::Inaccurate | PassOutcome::Complete => {
                if self.using_bullseye && !bullseye_choice { (false, false, false) }
                else { (true, scatters_single_direction, false) }
            }
            other => panic!("Unexpected pass result for ttm: {other:?}"),
        };

        let seq = ScatterPlayer::build_sequence(&ScatterPlayerParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
            thrown_player_id: self.thrown_player_id.clone(),
            thrown_player_state: self.thrown_player_state,
            thrown_player_has_ball: self.thrown_player_has_ball,
            thrown_player_coordinate: thrower_coordinate,
            throw_scatter,
            has_swoop,
            deviates,
            is_kicked: self.is_kicked_player,
        });

        // Java bb2025 StepDispatchScatterPlayer:129-131 publishes USING_BULLSEYE,
        // IS_KICKED_PLAYER and OLD_DEFENDER_STATE after pushing the scatter sequence.
        // (This class serves BB2025 only; bb2020 has its own StepDispatchScatterPlayer, which
        // publishes nothing.)
        // From BULLSEYE_SCATTER_CHOICE head :120 publishes PASS_RESULT in USING_BULLSEYE's place
        // (StepSwoop and StepInitScatterPlayer offer Bullseye on an ACCURATE throw).
        let mut outcome = StepOutcome::next().push_seq(seq);
        outcome = if bullseye_choice {
            outcome.publish(StepParameter::PassResultParam(self.pass_result))
        } else {
            outcome.publish(StepParameter::UsingBullseye(self.using_bullseye))
        };
        outcome = outcome.publish(StepParameter::IsKickedPlayer(self.is_kicked_player));
        outcome = outcome.publish(StepParameter::OldDefenderState(
            self.old_player_state.unwrap_or(PlayerState(0)),
        ));
        // §U1.5 ILL_CARRY_YOU (0909 StepDispatchScatterPlayer.java:131): a thrown player is not
        // a carried one.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU) {
            outcome = outcome.publish(StepParameter::IsCarriedPlayer(false));
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        for (rules, expect_publish) in [(Rules::Bb2025, true)] {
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

    /// `bb2025/ttm/StepDispatchScatterPlayer.java:124-126` always passes `deviate = false`, and
    /// `bb2025/ScatterPlayer.java` gives INIT_SCATTER_PLAYER no PASS_DEVIATES at all.
    #[test]
    fn the_bb2025_scatter_sequence_never_carries_a_deviate() {
        let mut game = make_game();
        for result in [PassOutcome::Fumble, PassOutcome::Inaccurate, PassOutcome::Complete] {
            let mut step = StepDispatchScatterPlayer::new();
            step.pass_result = result;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let init = out.pushes[0].iter()
                .find(|s| s.step_id == StepId::InitScatterPlayer)
                .expect("the scatter sequence is pushed");
            assert!(!init.params.iter().any(|p| matches!(p, StepParameter::PassDeviates(_))), "{result:?}");
            assert!(init.params.iter().any(|p| matches!(p,
                StepParameter::ThrowScatter(v) if *v == (result != PassOutcome::Fumble))), "{result:?}");
        }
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

    /// Regression test: Java `hasUsableSkillProperty` requires `!state.isDistracted()`,
    /// where `isDistracted() = isConfused() || isHypnotized()`. A hypnotized-but-not-confused
    /// thrown player must still be treated as "not usable" (no single-direction scatter /
    /// no Swoop step), matching Java exactly.
    #[test]
    fn hypnotized_not_confused_thrown_player_is_still_distracted() {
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
        // Hypnotized but NOT confused: Java still treats this as "distracted" -> not usable.
        step.old_player_state = Some(PS::new(ffb_model::enums::PS_STANDING).change_hypnotized(true));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        // No Swoop step should be pushed: scatters_single_direction must be false.
        assert_eq!(out.pushes[0][0].step_id, StepId::InitScatterPlayer,
            "hypnotized thrown player must not trigger single-direction Swoop scatter");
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

    /// Java bb2025 StepDispatchScatterPlayer.toJsonValue (:136-146) / initFrom (:149-160).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::{PS_STANDING, PS_PRONE};
        let mut step = StepDispatchScatterPlayer::new();
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        step.thrown_player_has_ball = true;
        step.is_kicked_player = true;
        step.using_bullseye = true;
        step.pass_result = PassOutcome::Inaccurate;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["passResult"], "INACCURATE");
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["oldDefenderState"], PlayerState::new(PS_PRONE).0);
        assert_eq!(obj["usingBullseye"], true);
        let mut back = StepDispatchScatterPlayer::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_PRONE)));
        assert!(back.thrown_player_has_ball && back.is_kicked_player && back.using_bullseye);
        assert_eq!(back.pass_result, PassOutcome::Inaccurate);
    }

    /// §U1.5 BULLSEYE_SCATTER_CHOICE (head StepDispatchScatterPlayer.java:102-120): PASS_RESULT
    /// is published in USING_BULLSEYE's place and a legacy USING_BULLSEYE no longer skips the
    /// throw scatter.
    #[test]
    fn the_pass_result_goes_on_to_the_scatter_from_the_switch_on() {
        for (rev, on) in [("base", false), ("93d2af347", true)] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            let mut step = StepDispatchScatterPlayer::new();
            step.pass_result = PassOutcome::Complete;
            step.using_bullseye = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Complete))), on, "{rev}");
            assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(_))), !on, "{rev}");
            let init = out.pushes[0].iter().find(|s| s.step_id == StepId::InitScatterPlayer).unwrap();
            assert!(init.params.iter().any(|p| matches!(p, StepParameter::ThrowScatter(v) if *v == on)), "{rev}");
        }
    }
}
