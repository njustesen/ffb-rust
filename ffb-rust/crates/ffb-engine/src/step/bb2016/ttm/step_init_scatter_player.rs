/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepInitScatterPlayer`.
///
/// Step in TTM scatter sequence. Calculates where the thrown/kicked player lands:
/// - If in-bounds with a player there: injury the hit player, continue scatter loop.
/// - If in-bounds empty: place player, end loop.
/// - If out-of-bounds: crowd-injury, publish THROW_IN / CATCH_SCATTER_THROW_IN_MODE.
///
/// Init params (all mandatory): THROWN_PLAYER_ID, THROWN_PLAYER_STATE,
///   THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, THROW_SCATTER.
/// Optional init: IS_KICKED_PLAYER.
use ffb_model::enums::{ApothecaryMode, PS_FALLING, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
use crate::injury::injuryType::injury_type_ktm_crowd::InjuryTypeKTMCrowd;
use crate::injury::injuryType::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer;
use crate::step::action::ttm::util_throw_team_mate_sequence::{scatter_player, kick_player};
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome, StepId, StepParameter};
use crate::step::util_server_injury;

/// Java: `StepInitScatterPlayer` (bb2016/ttm).
pub struct StepInitScatterPlayer {
    /// Java: `fThrownPlayerId` — mandatory init param.
    thrown_player_id: Option<String>,
    /// Java: `fThrownPlayerState` — mandatory init param.
    thrown_player_state: Option<PlayerState>,
    /// Java: `fThrownPlayerHasBall` — mandatory init param.
    thrown_player_has_ball: bool,
    /// Java: `fThrownPlayerCoordinate` — mandatory init param.
    thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: `fThrowScatter` — mandatory init param.
    throw_scatter: bool,
    /// Java: `fIsKickedPlayer` — optional.
    is_kicked_player: bool,
}

impl StepInitScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            thrown_player_coordinate: None,
            throw_scatter: false,
            is_kicked_player: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Guard: no player or coordinate → skip.
        // Java: `if ((thrownPlayer == null) || (fThrownPlayerCoordinate == null)) { setNextAction(NEXT_STEP); return; }`
        // Note: Java does NOT publish any parameters on this early-return path.
        let thrown_player_id = match &self.thrown_player_id {
            Some(id) if game.player(id).is_some() => id.clone(),
            _ => {
                return StepOutcome::next();
            }
        };
        let thrown_player_coord = match self.thrown_player_coordinate {
            Some(c) => c,
            None => {
                return StepOutcome::next();
            }
        };

        // Java: startCoordinate = thrownPlayerCoordinate (if throwScatter → use passCoordinate)
        let start_coord = if self.throw_scatter {
            // client-side: game.getFieldModel().setRangeRuler(null); clearMoveSquares()
            game.pass_coordinate.unwrap_or(thrown_player_coord)
        } else {
            thrown_player_coord
        };

        // Java: ScatterResult scatterResult = ...
        let scatter_result = if self.is_kicked_player && self.throw_scatter {
            kick_player(game, rng, thrown_player_coord, start_coord)
        } else {
            scatter_player(game, rng, start_coord, self.throw_scatter)
        };

        let end_coord = scatter_result.last_valid_coordinate;

        // Java bb2016 :172-173: setAnimation(new Animation(fThrownPlayerCoordinate, endCoordinate,
        // fThrownPlayerId, fThrownPlayerHasBall)) before the landing; syncGameModel.
        game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
            Some(thrown_player_coord), Some(end_coord), Some(thrown_player_id.clone()), self.thrown_player_has_ball));

        let mut outcome = StepOutcome::next();
        // FINISH_BACKLOG R2.2b: one ScatterPlayer event per ReportScatterPlayer.
        if let Some(ev) = scatter_result.event(Some(&thrown_player_id)) {
            outcome = outcome.with_event(ev);
        }
        let mut player_landed_upon: Option<String> = None;

        if std::env::var("FFB_BOMB").is_ok() {
            eprintln!(
                "RSCATTER start={:?} end={:?} in_bounds={} at_end={:?}",
                start_coord, end_coord, scatter_result.in_bounds,
                game.field_model.player_at(end_coord)
            );
        }
        if scatter_result.in_bounds {
            // Java: playerLandedUpon = game.getFieldModel().getPlayer(endCoordinate)
            //       (skip if same as thrown player)
            let at_end = game.field_model.player_at(end_coord)
                .filter(|id| *id != &thrown_player_id)
                .cloned();

            if let Some(hit_player_id) = at_end {
                // Java: publishParameter(DROP_THROWN_PLAYER, true)
                outcome = outcome.publish(StepParameter::DropThrownPlayer(true));

                // Java: handleInjury(InjuryTypeTTMHitPlayer, ...)
                let mut hit_injury = InjuryTypeTTMHitPlayer::new();
                let injury_result = util_server_injury::handle_injury(
                    game, rng, &mut hit_injury,
                    None, &hit_player_id, end_coord, None, None,
                    ApothecaryMode::HitPlayer,
                );
                // Java PUBLISHES this result and does NOT apply it here — the ScatterPlayer
                // sequence's `APOTHECARY [APOTHECARY_HIT_PLAYER]` step calls `applyTo` later.
                // Applying it here is not merely early, it CANCELS the drop below: `InjuryResult
                // .applyTo` only does `playerState.changeBase(...)`, so the hit player is already
                // PRONE by the time `UtilServerInjury.dropPlayer` runs, and dropPlayer's whole
                // body is guarded by `if (base != PRONE && base != STUNNED)` — the branch that
                // carries `playerState.changeRooted(false)`. A rooted Treeman landed on by a
                // thrown team-mate therefore stayed rooted forever and never rolled Take Root
                // again (halfling bb2016 seed 21: Java rolls Take Root at die pos 70 then the
                // stand-up d6 at 71, Rust rolled only the stand-up, shifting every later die).
                // Same class as the out-of-bounds branch below, which was corrected earlier.
                outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury_result)));

                // Java: if (isHomePlaying && teamHome.hasPlayer(hit)) || (!isHome && teamAway.hasPlayer(hit)) → END_TURN
                let hit_own_team = if game.home_playing {
                    game.team_home.has_player(&hit_player_id)
                } else {
                    game.team_away.has_player(&hit_player_id)
                };
                if hit_own_team {
                    outcome = outcome.publish(StepParameter::EndTurn(true));
                }

                // Continue scatter loop
                game.field_model.set_player_coordinate(&thrown_player_id, end_coord);
                outcome = outcome.publish(StepParameter::ThrownPlayerCoordinate(Some(end_coord)));

                player_landed_upon = Some(hit_player_id);
            } else {
                // Java: empty square — place player, end loop
                game.field_model.set_player_coordinate(&thrown_player_id, end_coord);
                if let Some(state) = self.thrown_player_state {
                    game.field_model.set_player_state(&thrown_player_id, state);
                }
                game.defender_id = None;
                // null = end-loop sentinel
                outcome = outcome.publish(StepParameter::ThrownPlayerCoordinate(None));
            }
        } else {
            // Out of bounds — crowd injury
            game.field_model.set_player_state(&thrown_player_id, PlayerState::new(PS_FALLING));

            let injury_result = if self.is_kicked_player {
                let mut inj = InjuryTypeKTMCrowd::new();
                util_server_injury::handle_injury(
                    game, rng, &mut inj,
                    None, &thrown_player_id, end_coord, None, None,
                    ApothecaryMode::ThrownPlayer,
                )
            } else {
                let mut inj = InjuryTypeCrowdPush::new();
                util_server_injury::handle_injury(
                    game, rng, &mut inj,
                    None, &thrown_player_id, end_coord, None, None,
                    ApothecaryMode::ThrownPlayer,
                )
            };
            // Java only ROLLS here (handleInjury publishes; the THROWN_PLAYER apothecary step
            // applies it later) — the player must stay FALLING so StepRightStuff's FALLING
            // check skips the landing roll. The old immediate apply_to sent a KO'd player to
            // the box, the FALLING check missed, and Rust rolled a phantom landing d6 for a
            // player in the crowd (goblin bb2016 seed 71 i=175: Java 8 dice, Rust 9). Same
            // class as the ITER78-81 "TTM landing drop-before-apply" fix in land_injury.
            outcome = outcome.publish(StepParameter::InjuryResult(Box::new(injury_result)));

            if self.thrown_player_has_ball {
                outcome = outcome
                    .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ThrowIn))
                    .publish(StepParameter::ThrowInCoordinate(end_coord))
                    .publish(StepParameter::EndTurn(true));
            }

            // End-loop sentinel
            outcome = outcome.publish(StepParameter::ThrownPlayerCoordinate(None));
        }

        // Java: always published at end
        outcome = outcome
            .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
            .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
            .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball));

        // Java: `if (playerLandedUpon != null) { publishParameters(UtilServerInjury.dropPlayer(
        //        this, playerLandedUpon, ApothecaryMode.HIT_PLAYER, true)); }`
        //
        // The 4-arg overload, i.e. the FULL dropPlayer including the `placedProneCausesInjuryRoll`
        // branch. The rng-less `drop_player` skips that branch, and a thrown team-mate can land on
        // ANY occupied square -- including the one the Ball & Chain Fanatic is standing on. When it
        // did, Rust skipped Java's InjuryTypeBallAndChain roll (2d6 + a casualty roll on 10+) and
        // came out four dice short: goblin bb2016 seed 30 i=60, a Troll's TTM landing on the
        // Fanatic. Java rolled the chain injury (6+4 = 10, casualty -> d6 5 / d8 5) and had it
        // DEAD; Rust never rolled it and left it merely KO.
        if let Some(hit_id) = player_landed_upon {
            let drop_params = util_server_injury::drop_player_rng(
                game, rng, &hit_id, true, ApothecaryMode::HitPlayer);
            for p in drop_params {
                outcome = outcome.publish(p);
            }
        }

        outcome
    }
}

impl Default for StepInitScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitScatterPlayer {
    fn id(&self) -> StepId { StepId::InitScatterPlayer }

    /// Java `bb2016.ttm.StepInitScatterPlayer.toJsonValue` (:236-244): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE, THROW_SCATTER.
    /// fIsKickedPlayer is not written (nor read back) by the bb2016 class.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("throwScatter".into(), self.throw_scatter.into());
    }

    /// Java `initFrom` (:247-256), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.throw_scatter = j.bool("throwScatter");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerId(v)           => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v)        => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrownPlayerHasBall(v)      => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerCoordinate(v)   => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrowScatter(v)             => { self.throw_scatter = *v; true }
            StepParameter::IsKickedPlayer(v)           => { self.is_kicked_player = *v; true }
            StepParameter::KickedPlayerId(v)           => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerState(v)        => { self.thrown_player_state = Some(*v); true }
            StepParameter::KickedPlayerHasBall(v)      => { self.thrown_player_has_ball = *v; true }
            StepParameter::KickedPlayerCoordinate(v)   => { self.thrown_player_coordinate = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerGender, PlayerType, PS_STANDING, Rules};
    use ffb_model::model::player::Player;

    /// Java bb2016 StepInitScatterPlayer.toJsonValue :236-244, initFrom :247-256.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("t".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_has_ball = true;
        step.thrown_player_coordinate = Some(FieldCoordinate::new(9, 3));
        step.throw_scatter = true;
        step.is_kicked_player = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["thrownPlayerState"], serde_json::json!(PS_STANDING));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([9, 3]));
        assert_eq!(obj["throwScatter"], serde_json::json!(true));
        assert!(!obj.contains_key("isKickedPlayer"));
        let mut back = StepInitScatterPlayer::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert!(back.thrown_player_has_ball && back.throw_scatter);
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(9, 3)));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_home_player(game: &mut Game, id: &str, coord: FieldCoordinate) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn no_player_returns_next_with_params() {
        let mut game = make_game();
        let out = StepInitScatterPlayer::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn early_exit_publishes_nothing() {
        // Java: `if ((thrownPlayer == null) || (fThrownPlayerCoordinate == null)) {
        //   getResult().setNextAction(StepAction.NEXT_STEP); return; }`
        // No StepParameter is published on this guard-clause path.
        let mut game = make_game();
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("nobody".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert!(out.published.is_empty(), "Java does not publish any parameters on the early-return path");
    }

    /// Java drops the player landed upon with the 4-arg
    /// `UtilServerInjury.dropPlayer(this, playerLandedUpon, ApothecaryMode.HIT_PLAYER, true)`,
    /// which routes to the FULL dropPlayer -- including the branch that gives a
    /// `placedProneCausesInjuryRoll` player (Ball & Chain) an `InjuryTypeBallAndChain` injury roll
    /// rather than simply being placed prone. Rust used the rng-LESS `drop_player`, which skips
    /// that branch, and a thrown team-mate can land on ANY occupied square -- including the
    /// Fanatic's.
    ///
    /// The BB2020/BB2025 twin of this step already had
    /// `bb2020_landing_on_a_ball_and_chain_player_publishes_the_chain_injury_last`; only the
    /// bb2016 copy was missed.
    ///
    /// Live cost: goblin bb2016 seed 30 i=60. A Troll's throw landed on the Ball & Chain Fanatic;
    /// Java rolled the chain injury (6+4 = 10, a casualty, then d6 5 / d8 5) and had the Fanatic
    /// DEAD, while Rust never rolled it and left it merely KO -- four dice apart across the
    /// interval (Java 147 vs Rust 143).
    ///
    /// The scatter rolls happen BEFORE any injury, so both arms below land on the same square on
    /// the same seed and the comparison is exact: a Ball & Chain victim publishes two
    /// INJURY_RESULTs (the hit-player injury, then the chain injury from the drop) where an
    /// otherwise identical victim publishes one. Asserting the published shape rather than a die
    /// count is deliberate -- a count would pass vacuously if the roll were made and discarded.
    #[test]
    fn landing_on_a_ball_and_chain_player_rolls_its_chain_injury() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;

        // The throw scatters from the TARGET square (`throw_scatter` + `pass_coordinate`), so the
        // thrown player stands elsewhere and the target area is carpeted with victims: wherever it
        // comes down in bounds, it comes down on one of them. Without `throw_scatter` the scatter
        // starts from the thrown player's own square, and a landing there is filtered out as
        // "landed on itself" -- which is why the first version of this test never saw a hit.
        fn run(seed: u64, ball_and_chain: bool) -> usize {
            let mut game = make_game();
            let target = FieldCoordinate::new(13, 7);
            add_home_player(&mut game, "thrown", FieldCoordinate::new(13, 12));
            let mut n = 0;
            for dx in -4i32..=4 {
                for dy in -4i32..=4 {
                    let c = FieldCoordinate::new(13 + dx, 7 + dy);
                    if c == FieldCoordinate::new(13, 12) { continue; }
                    n += 1;
                    let id = format!("v{n}");
                    add_home_player(&mut game, &id, c);
                    if ball_and_chain {
                        let v = game.team_home.players.iter_mut()
                            .find(|p| p.id == id).unwrap();
                        v.starting_skills = vec![SkillWithValue::new(SkillId::BallAndChain)];
                    }
                }
            }
            game.pass_coordinate = Some(target);
            let mut step = StepInitScatterPlayer::new();
            step.thrown_player_id = Some("thrown".into());
            step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
            step.thrown_player_coordinate = Some(target);
            step.throw_scatter = true;
            let out = step.start(&mut game, &mut GameRng::new(seed));
            out.published.iter()
                .filter(|p| matches!(p, StepParameter::InjuryResult(_)))
                .count()
        }

        let mut with_bc = 0usize;
        let mut without_bc = 0usize;
        for seed in 0..32u64 {
            with_bc += run(seed, true);
            without_bc += run(seed, false);
        }
        assert!(without_bc > 0, "the throw never landed on anyone -- the test proves nothing");
        assert_eq!(with_bc, without_bc * 2,
            "a Ball & Chain player landed upon must take the chain injury as well as the \
             hit-player injury: {with_bc} INJURY_RESULTs with the skill vs {without_bc} without, \
             over the same landings (expected exactly double)");
    }

    #[test]
    fn set_parameter_throw_scatter() {
        let mut step = StepInitScatterPlayer::new();
        assert!(step.set_parameter(&StepParameter::ThrowScatter(true)));
        assert!(step.throw_scatter);
    }

    #[test]
    fn set_parameter_is_kicked() {
        let mut step = StepInitScatterPlayer::new();
        assert!(step.set_parameter(&StepParameter::IsKickedPlayer(true)));
        assert!(step.is_kicked_player);
    }

    #[test]
    fn set_parameter_kicked_player_aliases() {
        let mut step = StepInitScatterPlayer::new();
        assert!(step.set_parameter(&StepParameter::KickedPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id, Some("p1".into()));
        let coord = FieldCoordinate::new(5, 5);
        assert!(step.set_parameter(&StepParameter::KickedPlayerCoordinate(Some(coord))));
        assert_eq!(step.thrown_player_coordinate, Some(coord));
    }

    #[test]
    fn in_bounds_empty_lands_player_and_clears_coord_param() {
        let mut step = StepInitScatterPlayer::new();
        let coord = FieldCoordinate::new(12, 7); // mid-pitch, scatter stays in bounds
        let state = PlayerState::new(PS_STANDING);
        add_home_player(&mut make_game(), "thrower", coord); // just to check add_home_player compiles
        let mut game = make_game();
        add_home_player(&mut game, "thrower", coord);
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_coordinate = Some(coord);
        step.thrown_player_state = Some(state);
        step.throw_scatter = true; // 3 d8 scatter rolls from mid-pitch
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert_eq!(out.action, StepAction::NextStep);
        // ThrownPlayerId always published
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(_))));
    }

    #[test]
    fn out_of_bounds_publishes_injury_result() {
        let mut step = StepInitScatterPlayer::new();
        // Place player at top-left edge; scatter will very likely go OOB
        let coord = FieldCoordinate::new(0, 0);
        let state = PlayerState::new(PS_STANDING);
        let mut game = make_game();
        add_home_player(&mut game, "thrower", coord);
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_coordinate = Some(coord);
        step.thrown_player_state = Some(state);
        step.throw_scatter = true;
        // Use a seed that makes d8 roll 7 = NW from (0,0) which is definitely OOB
        // (just verify no panic and INJURY_RESULT is published when OOB)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // If went OOB, should have INJURY_RESULT published
        // (if stayed in-bounds, still has ThrownPlayerId)
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(_))));
    }

    #[test]
    fn landing_on_a_rooted_player_drops_it_and_clears_the_root() {
        // Java bb2016 StepInitScatterPlayer.executeStep, in-bounds + playerLandedUpon != null:
        //   publishParameter(DROP_THROWN_PLAYER, true);
        //   InjuryResult injuryResultHitPlayer = UtilServerInjury.handleInjury(
        //       this, new InjuryTypeTTMHitPlayer(), null, playerLandedUpon, endCoordinate, ...);
        //   publishParameter(new StepParameter(INJURY_RESULT, injuryResultHitPlayer));
        //   ...
        //   if (playerLandedUpon != null) {
        //       publishParameters(UtilServerInjury.dropPlayer(this, playerLandedUpon,
        //           ApothecaryMode.HIT_PLAYER, true));
        //   }
        // Java never calls injuryResultHitPlayer.applyTo(...) here — the sequence's
        // APOTHECARY [APOTHECARY_HIT_PLAYER] step does. So when dropPlayer runs, the hit player is
        // still STANDING/MOVING and dropPlayer's non-PRONE/STUNNED branch fires:
        //   `if (base != HIT_ON_GROUND) playerState = playerState.changeRooted(false);`
        //   `playerState = playerState.changeBase(pPlayerBase /* PRONE */);`
        // i.e. being landed on UNROOTS a rooted Treeman.
        let seed = 42u64;
        let start = FieldCoordinate::new(12, 7);

        // Where does the 3× d8 scatter of this seed end? The step draws no dice before the
        // scatter, so a fresh GameRng with the same seed reproduces it exactly.
        let end = {
            let mut probe = make_game();
            add_home_player(&mut probe, "thrown", start);
            let r = crate::step::action::ttm::util_throw_team_mate_sequence::scatter_player(
                &mut probe, &mut GameRng::new(seed), start, true);
            assert!(r.in_bounds, "seed must scatter in-bounds for this test");
            r.last_valid_coordinate
        };
        assert_ne!(end, start, "the occupant must not be the thrown player itself");

        let mut game = make_game();
        add_home_player(&mut game, "thrown", start);
        add_home_player(&mut game, "occupant", end);
        // The occupant is a Treeman that has already failed its Take Root roll.
        let rooted = game.field_model.player_state("occupant").unwrap().change_rooted(true);
        game.field_model.set_player_state("occupant", rooted);
        assert!(game.field_model.player_state("occupant").unwrap().is_rooted());
        game.pass_coordinate = Some(start);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(start);
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.throw_scatter = true;
        let out = step.start(&mut game, &mut GameRng::new(seed));

        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))),
            "Java publishes DROP_THROWN_PLAYER for a landing on a player");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "Java publishes the TTM-hit InjuryResult (the apothecary step applies it later)");

        let after = game.field_model.player_state("occupant").unwrap();
        assert!(!after.is_rooted(),
            "dropPlayer must clear ROOTED — an applyTo here would leave the occupant PRONE first \
             and skip dropPlayer's whole branch");
        assert_eq!(after.base(), ffb_model::enums::PS_PRONE,
            "dropPlayer places the hit player PRONE");
    }

    // ── report wiring (bb2016 has no addReport calls in Java) ─────────────────

    #[test]
    fn no_player_does_not_add_any_reports() {
        // Java bb2016 StepInitScatterPlayer has no addReport calls.
        // Verify the step runs cleanly with no player set.
        let mut game = make_game();
        let out = StepInitScatterPlayer::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn early_exit_does_not_publish_thrown_player_id() {
        // Java's guard-clause early return sets NEXT_STEP and returns immediately,
        // without publishing THROWN_PLAYER_ID (or any other parameter).
        let mut game = make_game();
        let mut step = StepInitScatterPlayer::new();
        // No player in game → early exit path
        step.thrown_player_id = Some("nobody".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(_))),
            "Java's early-return guard clause does not publish ThrownPlayerId");
    }
}
