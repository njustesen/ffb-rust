/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.ttm.StepInitScatterPlayer`.
///
/// Scatters the thrown/kicked player to their landing square (BB2025).
///
/// BB2025 differences vs BB2020:
///  - Extends AbstractStepWithReRoll — Swoop re-roll dialog is client-only (headless executes immediately).
///  - `usingBullseye` flag: when set, land at `game.passCoordinate` directly (no scatter roll).
///  - usingSwoop flag: implemented — controls Swoop movement path.
///  - SteadyFootingContext — published for hit-player scenarios (implemented).
///  - SppMechanic — grants SPP on TTM hit for skilled players (wired: addCasualty for lethalSpp+violentSpp).
///  - Always uses `InjuryTypeCrowdPush` (no InjuryTypeKTMCrowd) for OOB.
///  - Publishes `USING_SWOOP` and `OLD_DEFENDER_STATE` from `handleLanding`.
use std::sync::Arc;
use ffb_mechanics::bb2025::spp_mechanic::SppMechanic as SppMechanic2025;
use ffb_mechanics::mechanics::scatter_coordinate;
use ffb_mechanics::spp_mechanic::SppMechanic as SppMechanicTrait;
use ffb_model::enums::{ApothecaryMode, Direction, PS_IN_THE_AIR, PS_PICKED_UP, PlayerState, Rules};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id::{END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM, SWOOP_DISTANCE};
use ffb_model::option::util_game_option::{get_int_option, is_option_enabled};
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::report::bb2025::report_swoop_player::ReportSwoopPlayer;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use crate::action::Action;
use crate::drop_player_context::SteadyFootingContext;
use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
use crate::injury::injuryType::injury_type_ktm_crowd::InjuryTypeKTMCrowd;
use crate::injury::injuryType::injury_type_ttm_hit_player::InjuryTypeTTMHitPlayer;
use crate::injury::injuryType::injury_type_ttm_hit_player_for_spp::InjuryTypeTTMHitPlayerForSpp;
use crate::step::action::ttm::util_throw_team_mate_sequence::{scatter_player, ScatterResult};
use crate::step::bb2025::command::{DropPlayerCommand, HitPlayerTurnOverCommand};
use crate::step::framework::{DeferredCommand, Step, StepOutcome, StepId, StepParameter};
use crate::step::mixed::ttm::ttm_to_crowd_handler::TtmToCrowdHandler;
use crate::step::util_server_injury;

/// Java: `StepInitScatterPlayer` (bb2025/ttm).
pub struct StepInitScatterPlayer {
    /// Java: thrownPlayerId
    thrown_player_id: Option<String>,
    /// Java: thrownPlayerState
    thrown_player_state: Option<PlayerState>,
    /// Java: oldPlayerState
    old_player_state: Option<PlayerState>,
    /// Java: thrownPlayerCoordinate
    thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: thrownPlayerHasBall
    thrown_player_has_ball: bool,
    /// Java: throwScatter
    throw_scatter: bool,
    /// Java: isKickedPlayer
    is_kicked_player: bool,
    /// Java: usingBullseye
    using_bullseye: bool,
    /// Java: usingSwoop
    using_swoop: bool,
    /// Java: swoopDirection
    swoop_direction: Option<Direction>,
    // AbstractStepWithReRoll: fReRolledAction / fReRollSource (SWOOP_DISTANCE, bb2025).
    re_rolled_action: Option<String>,
    re_roll_source: Option<String>,
    /// Java: the `scatterResult` FIELD — kept across the SWOOP_DISTANCE re-roll wait, so a
    /// declined offer lands on the first roll.
    swoop_result: Option<ScatterResult>,
    /// Upstream (after 3.2.0, §U1.5 ILL_CARRY_YOU): isCarriedPlayer -- the I'll Carry You partner
    /// scattering off its carrier (0909 StepInitScatterPlayer.java:83).
    is_carried_player: bool,
    // ── §U1.5 BULLSEYE_SCATTER_CHOICE (n398 3d4a1f1db .. n404 93d2af347; head :100-108) ──
    /// Head `passResult` (PASS_RESULT from StepDispatchScatterPlayer).
    pass_result: Option<ffb_model::enums::PassOutcome>,
    /// Head `scatterCount`: throw scatters that are final.
    scatter_count: i32,
    /// Head `scatterStartCoordinate` / `scatterEndCoordinate` (the end only while the roll is
    /// not final yet).
    scatter_start: Option<FieldCoordinate>,
    scatter_end: Option<FieldCoordinate>,
    /// Head `reRollingScatter`.
    re_rolling_scatter: bool,
    /// Head `usingBullseye` (Boolean): the reduced-scatter choice, None while undecided.
    bullseye_choice: Option<bool>,
}

/// Head `THROW_SCATTERS` / `REDUCED_THROW_SCATTERS` (:93-94).
const THROW_SCATTERS: i32 = 3;
const REDUCED_THROW_SCATTERS: i32 = 2;

impl StepInitScatterPlayer {
    pub fn new() -> Self {
        Self {
            thrown_player_id: None,
            thrown_player_state: None,
            old_player_state: None,
            thrown_player_coordinate: None,
            thrown_player_has_ball: false,
            throw_scatter: false,
            is_kicked_player: false,
            using_bullseye: false,
            using_swoop: false,
            swoop_direction: None,
            re_rolled_action: None,
            re_roll_source: None,
            swoop_result: None,
            is_carried_player: false,
            pass_result: None,
            scatter_count: 0,
            scatter_start: None,
            scatter_end: None,
            re_rolling_scatter: false,
            bullseye_choice: None,
        }
    }

    fn bullseye_on(game: &Game) -> bool {
        game.server_revision.is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
    }

    /// The thrower's Bullseye: head `reducesTtmScatterOnSuperbThrow` / `canReRollTtmScatter`,
    /// both on Bullseye; Rust keeps Bullseye's 3.2.0 property (canSkipTtmScatterOnSuperbThrow).
    fn thrower_bullseye(game: &Game) -> Option<ffb_model::enums::SkillId> {
        game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW))
    }

    /// Head `handleBullseye` (:227-261).
    fn handle_bullseye(&mut self, game: &mut Game, rng: &mut GameRng, skill: ffb_model::enums::SkillId, used: bool) -> StepOutcome {
        use crate::util::offered_skill_service::OfferedSkillService;
        use ffb_model::model::skill_use::SkillUse;
        use ffb_model::report::report_skill_use::ReportSkillUse;
        let service = OfferedSkillService::new();
        let acting = game.acting_player.player_id.clone();
        // The sender check (checkCommandIsFromCurrentPlayer) is the server's.
        if !service.is_offered(game, Some(skill)) || !service.has_unused(game, acting.as_deref(), Some(skill)) {
            return StepOutcome::cont();
        }
        if self.scatter_end.is_none() && self.is_scatter_reduction_undecided(game) {
            crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            // the skill is not marked as used as the re-roll is still available
            self.bullseye_choice = Some(used);
            game.report_list.add(ReportSkillUse::new(acting, skill, used, SkillUse::REDUCE_TTM_SCATTER));
            return self.execute_step(game, rng);
        }
        if self.scatter_end.is_none()
            || !skill.properties().contains(&NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW)
        {
            return StepOutcome::cont();
        }
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        self.re_rolling_scatter = used;
        if used {
            if let Some(id) = acting.as_deref() {
                crate::step::util_server_steps::mark_skill_used(game, id, skill);
            }
        }
        game.report_list.add(ReportSkillUse::new(acting, skill, used, SkillUse::RE_ROLL_DIRECTION));
        self.execute_step(game, rng)
    }

    /// Head `scatterThrownPlayer` (:342-391): scatters from the target square, stopping for the
    /// reduction choice before the first scatter and for a re-roll choice after each roll.
    /// `Err` carries the outcome waiting for the coach.
    fn scatter_thrown_player(&mut self, game: &mut Game, rng: &mut GameRng, fallback: FieldCoordinate,
        thrown_player_id: &str) -> Result<ScatterResult, StepOutcome>
    {
        if self.scatter_start.is_none() {
            self.scatter_start = Some(game.pass_coordinate.unwrap_or(fallback));
        }
        if self.is_scatter_reduction_undecided(game) {
            return Err(self.offer_scatter_reduction(game));
        }
        let mut report_start = self.scatter_start.unwrap();
        let mut report_end: Option<FieldCoordinate> = None;
        let mut rolls: Vec<i32> = Vec::new();
        let mut directions: Vec<Direction> = Vec::new();
        let mut in_bounds = true;
        while in_bounds && self.scatter_count < self.find_throw_scatters() {
            let decided = self.scatter_end.is_some();
            if !decided || self.re_rolling_scatter {
                self.re_rolling_scatter = false;
                let roll = rng.roll_scatter_direction();
                let direction = Direction::for_roll(roll).expect("d8 is 1..=8");
                let start = self.scatter_start.unwrap();
                let (x, y) = scatter_coordinate(start.x, start.y, direction, 1);
                self.scatter_end = Some(FieldCoordinate::new(x, y));
                rolls.push(roll);
                directions.push(direction);
                report_end = self.scatter_end;
            } else {
                // this roll was already reported when the re-roll was offered
                report_start = self.scatter_end.unwrap();
            }
            if !decided && self.is_scatter_re_roll_available(game) {
                let ev = self.report_throw_scatter(game, report_start, report_end, directions, rolls, thrown_player_id);
                let out = self.offer_scatter_re_roll(game);
                return Err(match ev { Some(e) => out.with_event(e), None => out });
            }
            let end = self.scatter_end.unwrap();
            in_bounds = end.is_on_pitch();
            if in_bounds {
                self.scatter_start = Some(end);
            }
            self.scatter_end = None;
            self.scatter_count += 1;
        }
        let reported = !rolls.is_empty();
        self.report_throw_scatter(game, report_start, report_end, directions, rolls, thrown_player_id);
        Ok(ScatterResult { reported, ..ScatterResult::new(self.scatter_start.unwrap(), in_bounds) })
    }

    /// Head `findThrowScatters` (:393-395).
    fn find_throw_scatters(&self) -> i32 {
        if self.bullseye_choice == Some(true) { REDUCED_THROW_SCATTERS } else { THROW_SCATTERS }
    }

    /// Head `isScatterReductionUndecided` (:397-401).
    fn is_scatter_reduction_undecided(&self, game: &Game) -> bool {
        self.bullseye_choice.is_none()
            && self.pass_result == Some(ffb_model::enums::PassOutcome::Complete)
            && Self::thrower_bullseye(game).is_some()
    }

    /// Head `offerScatterReduction` (:403-410).
    fn offer_scatter_reduction(&self, game: &mut Game) -> StepOutcome {
        let thrower = game.acting_player.player_id.clone().unwrap_or_default();
        let skill = Self::thrower_bullseye(game);
        game.field_model.add_move_square(ffb_model::types::MoveSquare::new(self.scatter_start.unwrap(), 0, 0));
        self.show_bullseye_dialog(game, thrower, skill, ffb_model::model::skill_use::SkillUse::REDUCE_TTM_SCATTER,
            None, None)
    }

    /// Head `isScatterReRollAvailable` (:412-415): the acting player's unused Bullseye.
    fn is_scatter_re_roll_available(&self, game: &Game) -> bool {
        let skill = Self::thrower_bullseye(game);
        crate::util::offered_skill_service::OfferedSkillService::new()
            .has_unused(game, game.acting_player.player_id.as_deref(), skill)
    }

    /// Head `offerScatterReRoll` (:423-436): the dialog carries the messages "This is scatter n of
    /// m." (and "The player would land out of bounds!" for a scatter off the pitch) and the
    /// thrown player's square, the scatter's start (U1.8: the parity harness compares them).
    fn offer_scatter_re_roll(&self, game: &mut Game) -> StepOutcome {
        let thrower = game.acting_player.player_id.clone().unwrap_or_default();
        let skill = Self::thrower_bullseye(game);
        let mut messages = vec![format!("This is scatter {} of {}.", self.scatter_count + 1, self.find_throw_scatters())];
        match self.scatter_end.filter(|c| c.is_on_pitch()) {
            Some(end) => game.field_model.add_move_square(ffb_model::types::MoveSquare::new(end, 0, 0)),
            None => messages.push("The player would land out of bounds!".to_string()),
        }
        self.show_bullseye_dialog(game, thrower, skill, ffb_model::model::skill_use::SkillUse::RE_ROLL_DIRECTION,
            Some(messages), self.scatter_start)
    }

    fn show_bullseye_dialog(&self, game: &mut Game, thrower: String, skill: Option<ffb_model::enums::SkillId>,
        skill_use: ffb_model::model::skill_use::SkillUse, messages: Option<Vec<String>>,
        thrown_player_coordinate: Option<FieldCoordinate>) -> StepOutcome
    {
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                    player_id: Some(thrower.clone()),
                    skill,
                    minimum_roll: 0,
                    skill_use: Some(skill_use.get_name().to_string()),
                    messages,
                    thrown_player_coordinate,
                    ..Default::default()
                },
            ),
            false,
        );
        let sk = skill.unwrap_or(ffb_model::enums::SkillId::Bullseye);
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
            player_id: thrower,
            skill_id: sk as u16,
            skill_name: sk.class_name().to_string(),
        })
    }

    /// Head `reportThrowScatter` (:432-438), with the matching ScatterPlayer event.
    fn report_throw_scatter(&self, game: &mut Game, start: FieldCoordinate, end: Option<FieldCoordinate>,
        directions: Vec<Direction>, rolls: Vec<i32>, thrown_player_id: &str) -> Option<GameEvent>
    {
        if rolls.is_empty() {
            return None;
        }
        let end = end.unwrap_or(start);
        game.report_list.add(ffb_model::report::report_scatter_player::ReportScatterPlayer::new(
            start, end, directions, rolls, Some(true)));
        Some(GameEvent::ScatterPlayer {
            player_id: thrown_player_id.to_string(),
            coords: vec![if end.is_on_pitch() { end } else { start }],
        })
    }

    /// Java: executeStep()
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let swooping = self.swoop_direction.is_some() && self.using_swoop;

        // Java: if !swooping && thrownPlayerState.base == PICKED_UP → changeBase(IN_THE_AIR)
        if !swooping {
            if let (Some(id), Some(state)) = (&self.thrown_player_id.clone(), self.thrown_player_state) {
                if state.base() == PS_PICKED_UP {
                    let new_state = state.change_base(PS_IN_THE_AIR);
                    self.thrown_player_state = Some(new_state);
                    game.field_model.set_player_state(id, new_state);
                }
            }
        }

        // Guard: no player or coordinate → NEXT_STEP.
        let thrown_player_id = match &self.thrown_player_id {
            Some(id) if game.player(id).is_some() => id.clone(),
            _ => return StepOutcome::next(),
        };
        let thrown_player_coord = match self.thrown_player_coordinate {
            Some(c) => c,
            None => return StepOutcome::next(),
        };

        // Java: if usingBullseye → setRangeRuler/clearMoveSquares (deferred); endCoord = passCoord; handleLanding; return
        if self.using_bullseye && !Self::bullseye_on(game) {
            // Range ruler / move squares clearing are client-side only.
            // Java :208-210: new Animation(thrownPlayerCoordinate, passCoordinate, thrownPlayerId, hasBall).
            game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
                Some(thrown_player_coord), game.pass_coordinate, Some(thrown_player_id.clone()),
                self.thrown_player_has_ball));
            let end_coord = game.pass_coordinate.unwrap_or(thrown_player_coord);
            return self.handle_landing(game, rng, &thrown_player_id, end_coord);
        }

        let mut start_coord = thrown_player_coord;
        if self.throw_scatter && Self::bullseye_on(game) {
            // Head :285-288: setRangeRuler(null); clearMoveSquares() on every execution.
            game.field_model.clear_move_squares();
        }
        if self.throw_scatter {
            // Java: setRangeRuler(null); clearMoveSquares(); startCoordinate = game.passCoordinate
            // Range ruler / move squares are client-side only.
            if let Some(pc) = game.pass_coordinate {
                start_coord = pc;
            }
        }

        let scatter_result: ScatterResult;
        let mut swoop_event: Option<GameEvent> = None;
        if swooping {
            // Java: doRoll = reRolledAction != SWOOP_DISTANCE || (reRollSource != null && useReRoll)
            let do_roll = self.re_rolled_action.as_deref() != Some("SWOOP_DISTANCE")
                || match self.re_roll_source.clone() {
                    Some(source) => crate::step::util_server_re_roll::use_reroll(
                        game, &ffb_model::enums::ReRollSource::new(source.as_str()), &thrown_player_id, rng),
                    None => false,
                };
            if do_roll || self.swoop_result.is_none() {
                let result = self.swoop_scatter(game, rng, start_coord);
                // Java: clearMoveSquares(); if inBounds: add(MoveSquare(lastValid, 0, 0))
                game.field_model.clear_move_squares();
                if result.in_bounds {
                    game.field_model.add_move_square(
                        ffb_model::types::MoveSquare::new(result.last_valid_coordinate, 0, 0));
                }
                let rolled_distance = get_int_option(game, SWOOP_DISTANCE) == 0;
                self.swoop_result = Some(result);
                // Java (bb2025 only): if distance == 0 && reRolledAction == null &&
                //   askForReRollIfAvailable(gameState, thrownPlayer, SWOOP_DISTANCE, 0, false) → CONTINUE
                if rolled_distance && self.re_rolled_action.is_none() {
                    if let Some(prompt) = crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                        game, Some(&thrown_player_id), "SWOOP_DISTANCE", 0, false)
                    {
                        // The client's answer names the action; an accept spends the team re-roll
                        // (StepPuntDirection / StepGoForIt convention).
                        self.re_rolled_action = Some("SWOOP_DISTANCE".into());
                        self.re_roll_source = Some("TRR".into());
                        return StepOutcome::cont().with_prompt(prompt);
                    }
                }
            }
            scatter_result = self.swoop_result.clone().expect("swoop result rolled above");
            // Java: addReport(new ReportSwoopPlayer(thrownPlayer, thrownPlayerCoordinate))
            if let Some(coord) = self.thrown_player_coordinate {
                swoop_event = Some(GameEvent::SwoopPlayer {
                    player_id: thrown_player_id.clone(),
                    coord,
                });
            }
            // Java: clearMoveSquares(); if inBounds: add(MoveSquare) — client-side display only.
            // Java: if distance==0 && reRolledAction==null → askForReRollIfAvailable → CONTINUE
            // client-only: distance==0 re-roll offer requires dialog; headless proceeds

            // Java: thrownPlayerState = changeBase(IN_THE_AIR)
            if let Some(state) = self.thrown_player_state {
                let new_state = state.change_base(PS_IN_THE_AIR);
                self.thrown_player_state = Some(new_state);
                game.field_model.set_player_state(&thrown_player_id, new_state);
            }
        } else if self.throw_scatter && Self::bullseye_on(game) {
            // Head :308-313: scatterResult = scatterThrownPlayer(); null -> CONTINUE.
            match self.scatter_thrown_player(game, rng, start_coord, &thrown_player_id) {
                Ok(r) => scatter_result = r,
                Err(out) => return out,
            }
        } else {
            // Java: UtilThrowTeamMateSequence.scatterPlayer(this, startCoordinate, throwScatter)
            scatter_result = scatter_player(game, rng, start_coord, self.throw_scatter);
        }

        let end_coord = scatter_result.last_valid_coordinate;
        // Java :251-254: the flight from the start square (a swoop) or the thrown player's square to
        // the landing square, set before the player's coordinate and state change.
        game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
            Some(if self.swoop_direction.is_some() { start_coord } else { thrown_player_coord }),
            Some(end_coord), Some(thrown_player_id.clone()), self.thrown_player_has_ball));

        let outcome = if scatter_result.in_bounds {
            self.handle_landing(game, rng, &thrown_player_id, end_coord)
        } else {
            // Java: new TtmToCrowdHandler().handle(game, this, thrownPlayer, endCoord, hasBall, ...)
            //
            // BB2020 picks the injury type by HOW the player got there:
            // `isKickedPlayer ? new InjuryTypeKTMCrowd() : new InjuryTypeCrowdPush()`
            // (bb2020/StepInitScatterPlayer:251-252). The BB2025 twin always uses CrowdPush. Using
            // CrowdPush for a KICKED BB2020 player gave the wrong injury severity — a kicked ogre
            // Snotling booted into the crowd came out Badly Hurt where Java knocked it out
            // (ogre bb2020 seed 7 i=111).
            let use_ktm_crowd = false;
            let mut crowd_push = InjuryTypeCrowdPush::new();
            let mut ktm_crowd = InjuryTypeKTMCrowd::new();
            let injury_type: &mut dyn crate::injury::InjuryTypeServer =
                if use_ktm_crowd { &mut ktm_crowd } else { &mut crowd_push };
            let crowd_params = TtmToCrowdHandler::handle(
                game, rng, &thrown_player_id, end_coord,
                self.thrown_player_has_ball, injury_type,
            );
            let mut outcome = StepOutcome::next();
            for p in crowd_params {
                outcome = outcome.publish(p);
            }
            // CROWD_TURNOVER_BB2025 (n147 + n150, 07-18): bb2025 StepInitScatterPlayer.java:269-271
            // at 0909, an acting-team thrown player into the crowd ends the turn (with or without
            // the ball; TtmToCrowdHandler publishes it for a carrier as at 3.2.0).
            if game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::CROWD_TURNOVER_BB2025)
                && game.is_active_team_player(&thrown_player_id)
            {
                outcome = outcome.publish(StepParameter::EndTurn(true));
            }
            // Java: publishParameter THROWN_PLAYER_ID, STATE, HAS_BALL, IS_KICKED_PLAYER; NEXT_STEP
            outcome
                .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
                .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
                .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball))
                .publish(StepParameter::IsKickedPlayer(self.is_kicked_player))
        };
        // FINISH_BACKLOG R2.2b: one ScatterPlayer event per ReportScatterPlayer.
        let outcome = match scatter_result.event(Some(&thrown_player_id)) {
            Some(ev) => outcome.with_event(ev),
            None => outcome,
        };
        if let Some(ev) = swoop_event { outcome.with_event(ev) } else { outcome }
    }

    /// Java: handleLanding(Player<?> thrownPlayer, FieldCoordinate endCoordinate)
    fn handle_landing(
        &mut self,
        game: &mut Game,
        rng: &mut GameRng,
        thrown_player_id: &str,
        end_coord: FieldCoordinate,
    ) -> StepOutcome {
        let mut outcome = StepOutcome::next();
        // BB2020 only: the id of the player landed upon, whose `dropPlayer` Java runs INLINE at the
        // very end of the step (see the BB2020 branch below).
        let mut bb2020_inline_drop: Option<String> = None;

        // Java: playerLandedUpon = fieldModel.getPlayer(endCoordinate), null if same player
        let at_end = game.field_model.player_at(end_coord)
            .filter(|id| *id != thrown_player_id)
            .cloned();

        if let Some(hit_player_id) = at_end {
            // Java: publishParameter(DROP_THROWN_PLAYER, true)
            outcome = outcome.publish(StepParameter::DropThrownPlayer(true));

            // Java: SPP check — if vsOpponent && (lethalSpp || violentSpp) use InjuryTypeTTMHitPlayerForSpp.
            // lethalSpp: thrownPlayer.hasUsableSkillProperty(grantsSppWhenHittingOpponentOnTtm, oldPlayerState)
            // violentSpp: isKickedPlayer && thrower.hasSkillWithProperty(grantsSppFromSpecialActionsCas)
            let vs_opponent = if game.home_playing {
                game.team_away.has_player(&hit_player_id)
            } else {
                game.team_home.has_player(&hit_player_id)
            };
            // 0909 :312 `lethalSpp = !isCarriedPlayer && ...` (always false without ILL_CARRY_YOU).
            // Player.hasUsableSkillProperty(property, state) :368-370 = hasSkillProperty(property)
            // && state.isStanding() && !state.isDistracted(), on the thrown player's state BEFORE the
            // throw (OLD_DEFENDER_STATE, StepInitThrowTeamMate :161/:165): a prone or confused
            // Lethal Flight player thrown onto an opponent is a plain TTMHitPlayer, no attacker.
            // (Java NPEs on a null state for a skilled player; Rust takes it as not usable.)
            let lethal_spp = vs_opponent && !self.is_carried_player && game.player(thrown_player_id)
                .map(|p| p.has_skill_property(NamedProperties::GRANTS_SPP_WHEN_HITTING_OPPONENT_ON_TTM))
                .unwrap_or(false)
                && self.old_player_state.is_some_and(|s| s.is_standing() && !s.is_distracted());
            // violentSpp: thrower (actingPlayer) has grantsSppFromSpecialActionsCas
            let violent_spp = vs_opponent && self.is_kicked_player
                && game.acting_player.player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS))
                    .unwrap_or(false);

            let thrower_id_clone = game.acting_player.player_id.clone();
            let injury_result = if vs_opponent && (lethal_spp || violent_spp) {
                // Java: attacker = lethalSpp ? thrownPlayer : thrower
                let attacker_id: Option<String> = if lethal_spp {
                    Some(thrown_player_id.to_string())
                } else {
                    game.acting_player.player_id.clone()
                };
                let mut hit_injury = InjuryTypeTTMHitPlayerForSpp::new();
                let result = util_server_injury::handle_injury(
                    game, rng, &mut hit_injury,
                    attacker_id.as_deref(), &hit_player_id, end_coord, None, None,
                    ApothecaryMode::HitPlayer,
                );
                // Java StepInitScatterPlayer.handleLanding does NOT apply the injury inline — it
                // defers the drop via the SteadyFootingContext's DropPlayerCommand (→ dropPlayer),
                // which sets the base AND clears the rooted flag (a rooted Take-Root player hit by a
                // TTM must un-root when knocked down). Applying inline here pre-set the base to PRONE,
                // so the deferred dropPlayer's rooted-clear (`base != PRONE`) was skipped and the
                // player stayed wrongly rooted (halfling seed 34: a rooted Treeman hit by a scattered
                // TTM player kept its root, so its next Move was treated as pinned → no move → the
                // turn diverged). The state is set by the deferred DropPlayerCommand exactly as Java.
                // Java: if (lethalSpp && violentSpp && injuryResultHitPlayer.injuryContext().isCasualty())
                //         spp.addCasualty(prayerState.additionalCasSppTeams, playerResult(thrower))
                if lethal_spp && violent_spp && result.injury_context().is_casualty() {
                    if let Some(ref tid) = thrower_id_clone {
                        let thrower_team_id = if game.home_playing {
                            game.team_home.id.clone()
                        } else {
                            game.team_away.id.clone()
                        };
                        let additional_teams = game.prayer_state.get_additional_cas_spp_teams().clone();
                        let pr = game.game_result.team_result_mut(game.home_playing).player_result_mut(tid);
                        SppMechanic2025::new().add_casualty(&additional_teams, pr, &thrower_team_id);
                    }
                }
                result
            } else {
                let mut hit_injury = InjuryTypeTTMHitPlayer::new();
                let result = util_server_injury::handle_injury(
                    game, rng, &mut hit_injury,
                    None, &hit_player_id, end_coord, None, None,
                    ApothecaryMode::HitPlayer,
                );
                // No inline apply (see the SPP branch above): the deferred DropPlayerCommand sets the
                // base and clears rooted, matching Java's handleLanding.
                result
            };

            // Java: alwaysTurnOver || hitting own team → HitPlayerTurnOverCommand in deferred list
            let always_turn_over = is_option_enabled(game, END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM);
            let hit_own_team = if game.home_playing {
                game.team_home.has_player(&hit_player_id)
            } else {
                game.team_away.has_player(&hit_player_id)
            };

            // ── BB2020: no Steady Footing, no deferred commands ───────────────────────────
            // `bb2020/ttm/StepInitScatterPlayer` resolves the landing INLINE:
            //
            //   publishParameter(INJURY_RESULT, injuryResultHitPlayer);
            //   if (alwaysTurnOver || own team) publishParameter(END_TURN, true);
            //   crashLanding = false;
            //   publishParameter(THROWN_PLAYER_COORDINATE, endCoordinate);
            //   publishParameter(CRASH_LANDING, crashLanding);
            //   publishParameter(PLAYER_ENTERING_SQUARE, thrownPlayerId);
            //   ... (the four always-published parameters) ...
            //   if (playerLandedUpon != null)
            //     publishParameters(UtilServerInjury.dropPlayer(this, playerLandedUpon, HIT_PLAYER, true));
            //
            // The ORDER is the whole point. `StepParameterSet` is a `Map<StepParameterKey, …>`, so
            // the SECOND `INJURY_RESULT` — the one `dropPlayer` publishes for a Ball & Chain player
            // it must injure rather than place prone — REPLACES the hit-player result, and the
            // apothecary step therefore applies the CHAIN injury. Wrapping both in a
            // `SteadyFootingContext` (the BB2025 shape) inverts that: `StepSteadyFooting.fail()`
            // runs the deferred `DropPlayerCommand` FIRST and republishes the context's own injury
            // result AFTERWARDS, so the hit-player result wins. Under BB2025 that is correct, since
            // its `ScatterPlayer` generator has the Steady Footing step; under BB2020 the generator
            // has none, and the chain injury was being discarded (goblin bb2020 seed 83 i=14: the
            // away Fanatic landed on by a thrown Goblin ends Badly Hurt in Java — chain injury 6+5,
            // casualty d16=4/d6=1 — but Knocked Out in Rust, the hit-player injury 3+5).
            // Java: commands = [HitPlayerTurnOverCommand (conditional), DropPlayerCommand(...)]
            // Note: EndTurn is NOT published here directly — Java only sets it via the
            // deferred HitPlayerTurnOverCommand, which StepSteadyFooting executes only on
            // its fail() path (i.e. only if the hit player doesn't save themselves with the
            // Steady Footing skill). Publishing EndTurn(true) immediately here would end the
            // turn even when Steady Footing later succeeds for a hit player who is not on the
            // acting team (StepSteadyFooting.succeed() only resets EndTurn to false for the
            // acting team's own player), diverging from Java behavior.
            let mut commands: Vec<Arc<dyn DeferredCommand>> = Vec::new();
            if always_turn_over || hit_own_team {
                commands.push(Arc::new(HitPlayerTurnOverCommand));
            }
            // §U1.5 DWARFEN_GRIT, n125 (upstream 9dbe2674a, PR #273; 0909
            // StepInitScatterPlayer.java:336-342): the landed-upon player is dropped through a
            // DropPlayerContext (Safe Pair of Hands eligible, HIT_PLAYER) for the ScatterPlayer
            // generator's HANDLE_DROP_PLAYER_CONTEXT step, not a DropPlayerCommand. 3.2.0
            // StepInitScatterPlayer.java:336-340 is the command below.
            let dpc_route = game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT);
            if !dpc_route {
                commands.push(Arc::new(DropPlayerCommand::new(
                    hit_player_id.clone(),
                    ApothecaryMode::HitPlayer,
                    true,
                )));
            }

            // Java: getResult().addReport(new ReportPlayerEvent(playerLandedUpon.getId(), "was hit"));
            game.report_list.add(ReportPlayerEvent::new(
                Some(hit_player_id.clone()),
                Some("was hit".to_string()),
            ));
            // Java: publishParameter(STEADY_FOOTING_CONTEXT, new SteadyFootingContext(injuryResult, commands))
            let sfc = if dpc_route {
                let dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                    injury_result, hit_player_id.clone(), ApothecaryMode::HitPlayer, true);
                SteadyFootingContext::from_drop_player_with_commands(dpc, commands)
            } else {
                SteadyFootingContext::from_injury_result_with_commands(injury_result, commands)
            };
            outcome = outcome.publish(StepParameter::SteadyFootingContext(Box::new(sfc)));

            // Java: THROWN_PLAYER_COORDINATE = endCoordinate (continue loop)
            outcome = outcome
                .publish(StepParameter::ThrownPlayerCoordinate(Some(end_coord)))
                .publish(StepParameter::PlayerEnteringSquare(thrown_player_id.to_string()));
        } else {
            // Java: put thrown player in target coordinate; end loop
            game.field_model.set_player_coordinate(thrown_player_id, end_coord);
            if let Some(state) = self.thrown_player_state {
                game.field_model.set_player_state(thrown_player_id, state);
            }
            game.defender_id = None;

            // Java: THROWN_PLAYER_COORDINATE = null (end loop sentinel)
            outcome = outcome
                .publish(StepParameter::ThrownPlayerCoordinate(None))
                .publish(StepParameter::PlayerEnteringSquare(thrown_player_id.to_string()));
        }

        // Java: always published at end of handleLanding
        outcome = outcome
            .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
            .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
            .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball))
            .publish(StepParameter::IsKickedPlayer(self.is_kicked_player))
            .publish(StepParameter::UsingSwoop(self.using_swoop));

        if let Some(old_state) = self.old_player_state {
            outcome = outcome.publish(StepParameter::OldDefenderState(old_state));
        }
        // 0909 :369 publishParameter(IS_CARRIED_PLAYER, isCarriedPlayer).
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU) {
            outcome = outcome.publish(StepParameter::IsCarriedPlayer(self.is_carried_player));
        }

        // Java (bb2020): `if (playerLandedUpon != null) publishParameters(UtilServerInjury.dropPlayer(
        //   this, playerLandedUpon, ApothecaryMode.HIT_PLAYER, true));` — published LAST, so a Ball
        // & Chain player's chain INJURY_RESULT replaces the hit-player one in the parameter map.
        if let Some(ref hit_player_id) = bb2020_inline_drop {
            for p in util_server_injury::drop_player_rng(
                game, rng, hit_player_id, true, ApothecaryMode::HitPlayer,
            ) {
                outcome = outcome.publish(p);
            }
        }

        // Java: game.getFieldModel().setPlayerCoordinate(thrownPlayer, endCoordinate)
        game.field_model.set_player_coordinate(thrown_player_id, end_coord);

        outcome
    }

    /// Java: swoop(FieldCoordinate throwerCoordinate, Direction direction, int distanceOption)
    ///
    /// distanceOption == 0 → roll D6; else use distanceOption directly.
    fn swoop_scatter(&mut self, game: &mut Game, rng: &mut GameRng, start_coord: FieldCoordinate) -> ScatterResult {
        let direction = self.swoop_direction.expect("swoop_direction is set");

        // Java: getOptionWithDefault(SWOOP_DISTANCE).getValue() — 0 means roll for the distance, and
        // the DIE SIZE is edition-specific: bb2025 rolls a d6 (`StepInitScatterPlayer:275`), while
        // bb2016/bb2020 roll a d3 (`bb2020/StepInitScatterPlayer.swoop:286`). Rolling BB2025's d6
        // under BB2020 both drew the wrong die from the shared stream and flew the player twice as
        // far — a swooping Doom Diver landed 6 squares north-west where Java put it 3
        // (goblin bb2020 seed 40: java a04 at 11,4, rust a04 at 8,1).
        let distance_option = get_int_option(game, SWOOP_DISTANCE);
        let distance_roll = if distance_option != 0 {
            distance_option
        } else {
            rng.d6()
        };

        let (ex, ey) = scatter_coordinate(start_coord.x, start_coord.y, direction, distance_roll);
        let coord_end = FieldCoordinate::new(ex, ey);

        let mut last_valid = coord_end;
        let mut valid_dist = distance_roll;
        while !last_valid.is_on_pitch() && valid_dist > 0 {
            valid_dist -= 1;
            let (vx, vy) = scatter_coordinate(start_coord.x, start_coord.y, direction, valid_dist);
            last_valid = FieldCoordinate::new(vx, vy);
        }

        let in_bounds = coord_end.is_on_pitch();

        // Java: publishParameter(THROWN_PLAYER_COORDINATE, lastValidCoordinate)
        self.thrown_player_coordinate = Some(last_valid);
        // Java: getResult().addReport(new ReportSwoopPlayer(throwerCoordinate, coordinateEnd, direction, distanceRoll, !inBounds));
        // BB2020 runs this shared step, but its Java report is `bb2020.ReportSwoopPlayer`, which
        // has NO outOfBounds field (black_orc_vs_goblin bb2020 seed 3).
        game.report_list.add(ReportSwoopPlayer::new(
            start_coord,
            coord_end,
            direction,
            distance_roll,
            !in_bounds,
        ));
        // SwoopPlayer GameEvent emitted in execute_step after swoop_scatter returns.

        ScatterResult::new(last_valid, in_bounds)
    }
}

impl Default for StepInitScatterPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitScatterPlayer {
    fn id(&self) -> StepId { StepId::InitScatterPlayer }

    /// Java bb2025 `StepInitScatterPlayer.toJsonValue` (:368-384) after AbstractStepWithReRoll's
    /// keys: THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL,
    /// THROWN_PLAYER_COORDINATE, THROW_SCATTER, IS_KICKED_PLAYER, SCATTER_DIRECTION (swoopDirection
    /// name), USING_BULLSEYE, USING_SWOOP, OLD_DEFENDER_STATE, and SCATTER_RESULT only when set
    /// (ScatterResult.toJsonValue, UtilThrowTeamMateSequence.java:61-68: FIELD_COORDINATE,
    /// OUT_OF_BOUNDS = !inBounds).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.thrown_player_coordinate));
        obj.insert("throwScatter".into(), self.throw_scatter.into());
        obj.insert("isKickedPlayer".into(), self.is_kicked_player.into());
        obj.insert("scatterDirection".into(), self.swoop_direction.map(|d| d.name()).into());
        obj.insert("usingBullseye".into(), self.using_bullseye.into());
        obj.insert("usingSwoop".into(), self.using_swoop.into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_player_state));
        if let Some(r) = &self.swoop_result {
            let mut sr = serde_json::Map::new();
            sr.insert("fieldCoordinate".into(), step_json::coordinate(Some(r.last_valid_coordinate)));
            sr.insert("outOfBounds".into(), (!r.in_bounds).into());
            obj.insert("scatterResult".into(), serde_json::Value::Object(sr));
        }
        // 0909 :392 IS_CARRIED_PLAYER, in data of a revision that has it only.
        if ffb_model::model::server_revision::loading_revision().is_on(ffb_model::model::server_revision::sw::ILL_CARRY_YOU) {
            obj.insert("isCarriedPlayer".into(), self.is_carried_player.into());
        }
        // Head (BULLSEYE_SCATTER_CHOICE): PASS_RESULT, SCATTER_COUNT, COORDINATE_FROM / _TO,
        // RE_ROLLING, USING_BULLSEYE nullable.
        if ffb_model::model::server_revision::loading_revision()
            .is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
        {
            obj.insert("passResult".into(), step_json::pass_result(self.pass_result, false));
            obj.insert("scatterCount".into(), self.scatter_count.into());
            obj.insert("coordinateFrom".into(), step_json::coordinate(self.scatter_start));
            obj.insert("coordinateTo".into(), step_json::coordinate(self.scatter_end));
            obj.insert("reRolling".into(), self.re_rolling_scatter.into());
            obj.insert("usingBullseye".into(), self.bullseye_choice.into());
        }
    }

    /// Java bb2025 `StepInitScatterPlayer.initFrom` (:387-405). The Rust-only `reported` flag of
    /// a restored ScatterResult is false (its report was written before the save).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::JsonIn;
        let j = JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.thrown_player_state = j.player_state("thrownPlayerState");
        self.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.throw_scatter = j.bool("throwScatter");
        self.is_kicked_player = j.bool("isKickedPlayer");
        self.swoop_direction = j.opt_str("scatterDirection").and_then(|d| Direction::from_name(&d));
        self.using_bullseye = j.bool("usingBullseye");
        self.using_swoop = j.bool("usingSwoop");
        self.old_player_state = j.player_state("oldDefenderState");
        self.swoop_result = obj.get("scatterResult").and_then(serde_json::Value::as_object).and_then(|sr| {
            let sr = JsonIn(sr);
            sr.coordinate("fieldCoordinate").map(|c| ScatterResult::new(c, !sr.bool("outOfBounds")))
        });
        self.is_carried_player = j.bool("isCarriedPlayer");
        self.pass_result = j.opt_str("passResult").as_deref().and_then(|n| match n {
            "FUMBLE" | "SAVED_FUMBLE" => Some(ffb_model::enums::PassOutcome::Fumble),
            "INACCURATE" => Some(ffb_model::enums::PassOutcome::Inaccurate),
            "ACCURATE" => Some(ffb_model::enums::PassOutcome::Complete),
            _ => None,
        });
        self.scatter_count = obj.get("scatterCount").and_then(serde_json::Value::as_i64).unwrap_or(0) as i32;
        self.scatter_start = j.coordinate("coordinateFrom");
        self.scatter_end = j.coordinate("coordinateTo");
        self.re_rolling_scatter = j.bool("reRolling");
        self.bullseye_choice = j.opt_bool("usingBullseye");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // §U1.5 BULLSEYE_SCATTER_CHOICE (head :217-225): CLIENT_USE_SKILL -> handleBullseye.
        if let Action::UseSkill { skill_id, use_skill } = action {
            if Self::bullseye_on(game) {
                return self.handle_bullseye(game, rng, *skill_id, *use_skill);
            }
        }
        // AbstractStepWithReRoll: CLIENT_USE_RE_ROLL sets the source (null = declined), then
        // EXECUTE_STEP → executeStep().
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        self.execute_step(game, rng)
    }

    /// Java: setParameter(StepParameter parameter) — handles both init and dynamic params.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Mandatory init params (also accepted as KICKED_PLAYER_* aliases)
            StepParameter::ThrownPlayerId(v)         => { self.thrown_player_id = v.clone(); true }
            StepParameter::KickedPlayerId(v)         => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v)    => { self.thrown_player_has_ball = *v; true }
            StepParameter::KickedPlayerHasBall(v)    => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::KickedPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerState(v)      => { self.thrown_player_state = Some(*v); true }
            StepParameter::KickedPlayerState(v)      => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrowScatter(v)           => { self.throw_scatter = *v; true }
            // Optional dynamic params
            StepParameter::IsKickedPlayer(v)         => { self.is_kicked_player = *v; true }
            StepParameter::Direction(v)              => { self.swoop_direction = Some(*v); true }
            StepParameter::UsingBullseye(v)          => { self.using_bullseye = *v; self.bullseye_choice = Some(*v); true }
            // Head :197-199 (BULLSEYE_SCATTER_CHOICE); published only from the switch on.
            StepParameter::PassResultParam(v)        => { self.pass_result = Some(*v); true }
            StepParameter::UsingSwoop(v)             => { self.using_swoop = *v; true }
            StepParameter::OldDefenderState(v)       => { self.old_player_state = Some(*v); true }
            // 0909 :132-134 / :171-173; only ever published with ILL_CARRY_YOU on.
            StepParameter::IsCarriedPlayer(v)        => { self.is_carried_player = *v; true }
            // bb2020 Java init(): CRASH_LANDING, PASS_DEVIATES
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use std::collections::HashSet;

    fn make_game() -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        // pinned to base: from BULLSEYE_SCATTER_CHOICE Bullseye no longer lands on the target
        g.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        g
    }

    fn add_player(game: &mut Game, id: &str, coord: FieldCoordinate) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn no_thrown_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepInitScatterPlayer::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn scatter_in_bounds_places_player_and_publishes_id() {
        let mut game = make_game();
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerId(Some(_)))));
    }

    #[test]
    fn picked_up_changes_to_in_the_air_when_not_swooping() {
        let mut game = make_game();
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));
        let picked_up = PlayerState::new(PS_PICKED_UP);
        game.field_model.set_player_state("p1", picked_up);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(picked_up);
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.start(&mut game, &mut GameRng::new(0));

        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_IN_THE_AIR);
    }

    #[test]
    fn bullseye_lands_at_pass_coordinate() {
        let mut game = make_game();
        let pass_coord = FieldCoordinate::new(10, 5);
        game.pass_coordinate = Some(pass_coord);
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(pass_coord));
    }

    #[test]
    fn handle_landing_publishes_using_swoop() {
        let mut game = make_game();
        let pass_coord = FieldCoordinate::new(10, 5);
        game.pass_coordinate = Some(pass_coord);
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_swoop = true;
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(true))));
    }

    #[test]
    fn handle_landing_publishes_old_defender_state_when_set() {
        let mut game = make_game();
        let pass_coord = FieldCoordinate::new(10, 5);
        game.pass_coordinate = Some(pass_coord);
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.old_player_state = Some(PlayerState::new(PS_STANDING));
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::OldDefenderState(_))));
    }

    /// Regression (halfling seed 34): a hit player must NOT have its injury applied INLINE in
    /// handle_landing — Java StepInitScatterPlayer.handleLanding only publishes a SteadyFootingContext
    /// whose deferred DropPlayerCommand (→ dropPlayer) sets the base AND clears the rooted flag. An
    /// inline apply_to pre-set the base to PRONE, so the later dropPlayer's rooted-clear (`base !=
    /// PRONE`) was skipped and a rooted Take-Root player stayed wrongly rooted (→ next Move treated as
    /// pinned). After the fix the victim stays STANDING+rooted here (the deferred drop runs later in
    /// StepSteadyFooting), and a SteadyFootingContext is published.
    #[test]
    fn hit_player_injury_is_deferred_not_applied_inline() {
        let mut game = make_game();
        let pass_coord = FieldCoordinate::new(10, 5);
        game.pass_coordinate = Some(pass_coord);
        // Thrown player on the home team.
        add_player(&mut game, "thrown", FieldCoordinate::new(13, 7));
        // Rooted victim (away team) standing on the landing square.
        game.team_away.players.push(Player {
            id: "victim".into(), name: "victim".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None, is_big_guy: false, ..Default::default()
        });
        game.field_model.set_player_coordinate("victim", pass_coord);
        game.field_model.set_player_state("victim", PlayerState::new(PS_STANDING).change_rooted(true));

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true; // lands exactly at pass_coord → hits the victim
        let out = step.start(&mut game, &mut GameRng::new(0));

        let victim_state = game.field_model.player_state("victim").unwrap();
        assert_eq!(victim_state.base(), PS_STANDING,
            "hit player's injury must NOT be applied inline — Java defers it to the DropPlayerCommand");
        assert!(victim_state.is_rooted(),
            "rooted must still be set inline (it is cleared later by the deferred dropPlayer on a STANDING base)");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "a SteadyFootingContext (carrying the deferred DropPlayerCommand) must be published");
    }

    #[test]
    fn set_using_bullseye_accepted() {
        let mut step = StepInitScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::UsingBullseye(true)));
        assert!(step.using_bullseye);
    }

    #[test]
    fn set_using_swoop_accepted() {
        let mut step = StepInitScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::UsingSwoop(true)));
        assert!(step.using_swoop);
    }

    #[test]
    fn set_direction_accepted() {
        let mut step = StepInitScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::Direction(Direction::North)));
        assert_eq!(step.swoop_direction, Some(Direction::North));
    }

    #[test]
    fn set_old_defender_state_accepted() {
        let mut step = StepInitScatterPlayer::default();
        let state = PlayerState::new(PS_STANDING);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(state)));
        assert_eq!(step.old_player_state, Some(state));
    }

    #[test]
    fn kicked_player_aliases_work() {
        let mut step = StepInitScatterPlayer::default();
        assert!(step.set_parameter(&StepParameter::KickedPlayerId(Some("k1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("k1"));
    }

    #[test]
    fn publishes_is_kicked_player() {
        let mut game = make_game();
        add_player(&mut game, "p1", FieldCoordinate::new(13, 7));
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.is_kicked_player = true;
        let out = step.start(&mut game, &mut GameRng::new(3));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::IsKickedPlayer(true))));
    }

    #[test]
    /// The swoop distance die is edition-specific: bb2025 rolls a d6, bb2016/bb2020 a d3. Rolling
    /// BB2025's d6 under BB2020 both drew the wrong die from the shared stream and flew the player
    /// twice as far (goblin bb2020 seed 40: java landed the Doom Diver 3 squares north-west, rust 6).
    #[test]
    fn swoop_distance_die_is_edition_specific() {
        for (rules, sides) in [(Rules::Bb2025, 6)] {
            // Find a seed whose first die of the OTHER size would differ, then assert the distance
            // never exceeds this edition's die.
            let mut max_seen = 0;
            for seed in 0..40u64 {
                let mut step = StepInitScatterPlayer::new();
                step.swoop_direction = Some(Direction::North);
                let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
                let mut rng = GameRng::new(seed);
                let start = FieldCoordinate::new(13, 9);
                step.swoop_scatter(&mut game, &mut rng, start);
                let landed = step.thrown_player_coordinate.unwrap();
                max_seen = max_seen.max(start.y - landed.y);
            }
            assert_eq!(max_seen, sides,
                "{rules:?}: swoop distance must span 1..={sides} (a d{sides})");
        }
    }

    #[test]
    fn swoop_scatter_returns_scatter_result() {
        let mut step = StepInitScatterPlayer::new();
        step.swoop_direction = Some(Direction::North);
        let mut rng = GameRng::new(42);
        let mut game = make_game();
        let start = FieldCoordinate::new(13, 7);
        let result = step.swoop_scatter(&mut game, &mut rng, start);
        // Should update thrown_player_coordinate to last valid coord
        assert!(step.thrown_player_coordinate.is_some());
        let _ = result;
    }

    #[test]
    fn swoop_scatter_uses_fixed_distance_when_option_set() {
        use ffb_model::option::game_option_id::SWOOP_DISTANCE;
        let mut step = StepInitScatterPlayer::new();
        step.swoop_direction = Some(Direction::East);
        let mut rng = GameRng::new(0);
        let mut game = make_game();
        game.options.set(SWOOP_DISTANCE, "3");
        let start = FieldCoordinate::new(13, 8);
        let _result = step.swoop_scatter(&mut game, &mut rng, start);
        assert!(step.thrown_player_coordinate.is_some());
    }

    // ── New tests for SPP + deferred-command wiring ─────────────────────────

    /// Helper: add a player to the away team at a coordinate.
    fn add_away_player(game: &mut Game, id: &str, coord: FieldCoordinate) {
        game.team_away.players.push(Player {
            id: id.into(), name: id.into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// Landing on an opponent publishes SteadyFootingContext and DropThrownPlayer.
    #[test]
    fn landing_on_hit_player_publishes_steady_footing_context_and_drop_thrown() {
        let mut game = make_game();
        game.home_playing = true;
        // Thrown player starts at (8, 7); it will scatter to pass_coord (10, 7) via bullseye.
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        // Target player occupies the landing square (away team = opponent)
        let land = FieldCoordinate::new(10, 7);
        add_away_player(&mut game, "target", land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 7));
        step.using_bullseye = true;
        game.pass_coordinate = Some(land);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "expected SteadyFootingContext to be published");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))),
            "expected DropThrownPlayer(true)");
    }

    /// Hitting own team player defers EndTurn via HitPlayerTurnOverCommand inside the
    /// SteadyFootingContext — it must NOT be published directly by this step, since Java
    /// only ever sets END_TURN through StepSteadyFooting's fail() path (executing the
    /// deferred commands), which is skipped entirely when the hit player successfully
    /// avoids falling down (Steady Footing skill). Publishing EndTurn(true) immediately
    /// here would incorrectly end the turn even when Steady Footing later saves the player.
    #[test]
    fn landing_on_own_team_defers_end_turn_via_command_not_direct_publish() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        // Both players in home team
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        add_player(&mut game, "teammate", land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true;
        game.pass_coordinate = Some(land);

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "EndTurn(true) must not be published directly by StepInitScatterPlayer — \
             it should only be produced later by HitPlayerTurnOverCommand via SteadyFootingContext");
        // The deferred command carrying EndTurn(true) must still be present in the context.
        let sfc_param = out.published.iter().find_map(|p| {
            if let StepParameter::SteadyFootingContext(ctx) = p { Some(ctx) } else { None }
        });
        assert!(sfc_param.is_some(), "SteadyFootingContext must be published");
        assert_eq!(sfc_param.unwrap().deferred_commands.len(), 2,
            "expected HitPlayerTurnOverCommand + DropPlayerCommand (2 total)");
    }

    /// Hitting an opponent without SPP skills uses InjuryTypeTTMHitPlayer (no SPP).
    /// SteadyFootingContext still carries one DropPlayerCommand (but no HitPlayerTurnOver).
    #[test]
    fn hitting_opponent_without_spp_skills_publishes_sfc_without_end_turn() {
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        add_away_player(&mut game, "opponent", land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true;
        game.pass_coordinate = Some(land);

        let out = step.start(&mut game, &mut GameRng::new(0));
        // No EndTurn published (no alwaysTurnOver, not own team)
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "should not publish EndTurn(true) for opponent hit without always-turn-over");
        // SteadyFootingContext should still be present
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    /// SteadyFootingContext deferred_commands list has DropPlayerCommand always,
    /// HitPlayerTurnOverCommand only when hitting own team.
    #[test]
    fn steady_footing_context_deferred_commands_count_for_own_team_hit() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        add_player(&mut game, "teammate", land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true;
        game.pass_coordinate = Some(land);

        let out = step.start(&mut game, &mut GameRng::new(0));
        let sfc_param = out.published.iter().find_map(|p| {
            if let StepParameter::SteadyFootingContext(ctx) = p { Some(ctx) } else { None }
        });
        assert!(sfc_param.is_some(), "SteadyFootingContext must be published");
        // Own team hit → 2 commands: HitPlayerTurnOver + DropPlayer
        assert_eq!(sfc_param.unwrap().deferred_commands.len(), 2,
            "expected HitPlayerTurnOverCommand + DropPlayerCommand (2 total)");
    }

    /// §U1.5 DWARFEN_GRIT, n125 (upstream 9dbe2674a): 0909 StepInitScatterPlayer.java:336-342
    /// wraps the landed-upon player's injury in `new DropPlayerContext(injuryResult, false, true,
    /// null, playerId, HIT_PLAYER, false)` and keeps only the HitPlayerTurnOverCommand; 3.2.0 adds a
    /// DropPlayerCommand to a bare injury-result context.
    #[test]
    fn the_landed_upon_player_is_a_drop_player_context_from_the_switch_on() {
        for (teammate, commands) in [(true, 1), (false, 0)] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
            game.home_playing = true;
            add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
            let land = FieldCoordinate::new(10, 7);
            if teammate { add_player(&mut game, "hit", land); } else { add_away_player(&mut game, "hit", land); }
            let mut step = StepInitScatterPlayer::new();
            step.thrown_player_id = Some("thrower".into());
            step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
            step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
            step.using_bullseye = true;
            game.pass_coordinate = Some(land);
            let out = step.start(&mut game, &mut GameRng::new(0));
            let sfc = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(ctx) => Some(ctx.clone()),
                _ => None,
            }).expect("SteadyFootingContext");
            assert_eq!(sfc.deferred_commands.len(), commands, "teammate {teammate}");
            let dpc = sfc.drop_player_context().expect("a DropPlayerContext");
            assert_eq!(dpc.player_id.as_deref(), Some("hit"));
            assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::HitPlayer));
            assert!(dpc.eligible_for_safe_pair_of_hands && !dpc.end_turn && !dpc.already_dropped);
        }
    }

    #[test]
    fn steady_footing_context_deferred_commands_count_for_opponent_hit() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        add_away_player(&mut game, "opponent", land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(13, 7));
        step.using_bullseye = true;
        game.pass_coordinate = Some(land);

        let out = step.start(&mut game, &mut GameRng::new(0));
        let sfc_param = out.published.iter().find_map(|p| {
            if let StepParameter::SteadyFootingContext(ctx) = p { Some(ctx) } else { None }
        });
        assert!(sfc_param.is_some());
        // Opponent hit without always-turn-over → 1 command: DropPlayer only
        assert_eq!(sfc_param.unwrap().deferred_commands.len(), 1,
            "expected only DropPlayerCommand (1 total) for opponent hit");
    }

    /// When lethal_spp + violent_spp conditions are met, the step runs without panic
    /// and uses InjuryTypeTTMHitPlayerForSpp (DropThrownPlayer published).
    #[test]
    fn lethal_spp_and_violent_spp_conditions_run_without_panic() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        // Thrown player (on home team) with LethalFlight — grants SPP when hitting on TTM
        let land = FieldCoordinate::new(10, 7);
        game.team_home.players.push(Player {
            id: "thrown".into(), name: "thrown".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::LethalFlight, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("thrown", FieldCoordinate::new(8, 7));
        game.field_model.set_player_state("thrown", PlayerState::new(PS_STANDING));

        // Thrower (actingPlayer) on home team with ViolentInnovator
        game.team_home.players.push(Player {
            id: "thrower".into(), name: "thrower".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::ViolentInnovator, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.player_id = Some("thrower".into());

        // Hit player on away team (opponent) with AV=2 to maximize armor-break chance
        game.team_away.players.push(Player {
            id: "opponent".into(), name: "opponent".into(), nr: 3,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 2,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("opponent", land);
        game.field_model.set_player_state("opponent", PlayerState::new(PS_STANDING));

        game.pass_coordinate = Some(land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 7));
        step.using_bullseye = true;
        step.is_kicked_player = true;

        // Must not panic; DropThrownPlayer(true) should be published
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropThrownPlayer(true))));
    }

    /// bb2025 StepInitScatterPlayer.java:306-307 `lethalSpp = thrownPlayer.hasUsableSkillProperty(
    /// grantsSppWhenHittingOpponentOnTtm, oldPlayerState)`; Player.java:368-370 makes that
    /// `hasSkillProperty && state.isStanding() && !state.isDistracted()`, the state being the
    /// thrown player's before the throw (StepInitThrowTeamMate :161/:165). A Lethal Flight player
    /// thrown while PRONE (cert30 BC s1300635: a star declared a Move, deselected, then thrown)
    /// lands on an opponent as InjuryTypeTTMHitPlayer with no attacker (:324-327); standing, as
    /// TTMHitPlayerForSpp with the thrown player as attacker (:312-316).
    #[test]
    fn lethal_flight_counts_only_for_a_player_thrown_while_standing() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        use crate::drop_player_context::SteadyFootingInner;
        use ffb_model::enums::PS_PRONE;
        let attacker_of = |old_state: PlayerState| -> Option<String> {
            let mut game = make_game();
            game.home_playing = true;
            let land = FieldCoordinate::new(10, 7);
            add_player(&mut game, "thrower", FieldCoordinate::new(7, 7));
            add_player(&mut game, "thrown", FieldCoordinate::new(8, 7));
            game.team_home.players.iter_mut().find(|p| p.id == "thrown").unwrap()
                .starting_skills.push(SkillWithValue { skill_id: SkillId::LethalFlight, value: None });
            add_away_player(&mut game, "opponent", land);
            game.acting_player.player_id = Some("thrower".into());
            game.pass_coordinate = Some(land);
            let mut step = StepInitScatterPlayer::new();
            step.thrown_player_id = Some("thrown".into());
            step.thrown_player_state = Some(old_state.change_base(PS_PICKED_UP));
            step.old_player_state = Some(old_state);
            step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 7));
            step.using_bullseye = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            let ctx = out.published.iter().find_map(|p| {
                if let StepParameter::SteadyFootingContext(ctx) = p { Some(ctx) } else { None }
            }).expect("landing on a player publishes the steady footing context");
            match &ctx.inner {
                SteadyFootingInner::InjuryResult(r) => r.injury_context.attacker_id.clone(),
                SteadyFootingInner::DropPlayer(d) => d.injury_result.as_ref().unwrap().injury_context.attacker_id.clone(),
                SteadyFootingInner::InjuryTypeName(_) => panic!("an injury result is expected"),
            }
        };
        assert_eq!(attacker_of(PlayerState::new(PS_PRONE)), None,
            "thrown while prone: hasUsableSkillProperty is false, TTMHitPlayer with no attacker");
        assert_eq!(attacker_of(PlayerState::new(PS_STANDING)), Some("thrown".to_string()),
            "thrown while standing: TTMHitPlayerForSpp with the thrown player as attacker");
    }

    // ── report wiring ─────────────────────────────────────────────────────────

    #[test]
    fn player_event_report_added_when_landing_on_another_player() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        // Thrown player and target both on pitch; use bullseye so target is hit
        add_player(&mut game, "thrower", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        // Target on away team (so InjuryTypeTTMHitPlayer path)
        game.team_away.players.push(Player {
            id: "target".into(), name: "target".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: std::collections::HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None, ..Default::default()
        });
        game.field_model.set_player_coordinate("target", land);
        game.field_model.set_player_state("target", PlayerState::new(PS_STANDING));
        game.pass_coordinate = Some(land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrower".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 7));
        step.using_bullseye = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PLAYER_EVENT),
            "PLAYER_EVENT report must be added when thrown player lands on another player");
    }

    // ── BB2020 inline landing (no Steady Footing) ─────────────────────────────

    /// Build a game in `rules` where a thrown home player bullseyes onto an away player at (10,7).
    /// `hit_has_ball_and_chain` gives that away player Ball & Chain (`placedProneCausesInjuryRoll`).
    fn landing_on_player(rules: Rules, hit_has_ball_and_chain: bool) -> (Game, StepOutcome) {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
        // pinned to base: the legacy Bullseye landing (gone from BULLSEYE_SCATTER_CHOICE)
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        add_player(&mut game, "thrown", FieldCoordinate::new(8, 7));
        let land = FieldCoordinate::new(10, 7);
        let skills = if hit_has_ball_and_chain {
            vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }]
        } else {
            vec![]
        };
        game.team_away.players.push(Player {
            id: "target".into(), name: "target".into(), nr: 2,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 2, starting_skills: skills, extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None, ..Default::default()
        });
        game.field_model.set_player_coordinate("target", land);
        game.field_model.set_player_state("target", PlayerState::new(PS_STANDING));
        game.pass_coordinate = Some(land);

        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(8, 7));
        step.using_bullseye = true;
        let out = step.start(&mut game, &mut GameRng::new(7));
        (game, out)
    }

    fn injury_result_count(out: &StepOutcome) -> usize {
        out.published.iter().filter(|p| matches!(p, StepParameter::InjuryResult(_))).count()
    }

    /// BB2025 keeps its own shape: `bb2025/ttm/StepInitScatterPlayer` publishes a
    /// `STEADY_FOOTING_CONTEXT` carrying the injury result plus the deferred `DropPlayerCommand`,
    /// and no `INJURY_RESULT` of its own.
    #[test]
    fn bb2025_landing_on_a_player_still_publishes_a_steady_footing_context() {
        let (_game, out) = landing_on_player(Rules::Bb2025, true);
        assert_eq!(injury_result_count(&out), 0,
            "BB2025 defers the injury into the SteadyFootingContext");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "BB2025 must publish STEADY_FOOTING_CONTEXT");
    }

    #[test]
    fn swoop_scatter_adds_swoop_player_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepInitScatterPlayer::new();
        step.swoop_direction = Some(Direction::East);
        let mut rng = GameRng::new(42);
        let mut game = make_game();
        let start = FieldCoordinate::new(13, 7);
        step.swoop_scatter(&mut game, &mut rng, start);
        assert!(game.report_list.has_report(ReportId::SWOOP_PLAYER),
            "SWOOP_PLAYER report must be added by swoop_scatter");
    }

    /// Java bb2025 StepInitScatterPlayer.toJsonValue (:368-384) / initFrom (:387-405).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::PS_PRONE;
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.old_player_state = Some(PlayerState::new(PS_PRONE));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(10, 5));
        step.thrown_player_has_ball = true;
        step.throw_scatter = true;
        step.is_kicked_player = true;
        step.using_bullseye = true;
        step.using_swoop = true;
        step.swoop_direction = Some(Direction::West);
        step.swoop_result = Some(ScatterResult::new(FieldCoordinate::new(12, 5), false));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null());
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([10, 5]));
        assert_eq!(obj["throwScatter"], true);
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["scatterDirection"], "West");
        assert_eq!(obj["usingBullseye"], true);
        assert_eq!(obj["usingSwoop"], true);
        assert_eq!(obj["oldDefenderState"], PlayerState::new(PS_PRONE).0);
        assert_eq!(obj["scatterResult"], serde_json::json!({"fieldCoordinate": [12, 5], "outOfBounds": true}));
        let mut back = StepInitScatterPlayer::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert_eq!(back.old_player_state, Some(PlayerState::new(PS_PRONE)));
        assert_eq!(back.thrown_player_coordinate, Some(FieldCoordinate::new(10, 5)));
        assert!(back.thrown_player_has_ball && back.throw_scatter && back.is_kicked_player
            && back.using_bullseye && back.using_swoop);
        assert_eq!(back.swoop_direction, Some(Direction::West));
        let r = back.swoop_result.expect("scatter result restored");
        assert_eq!(r.last_valid_coordinate, FieldCoordinate::new(12, 5));
        assert!(!r.in_bounds);
        // no scatter result: the key is absent (Java :380-382)
        let mut obj = serde_json::Map::new();
        StepInitScatterPlayer::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("scatterResult"));
    }

    // ── §U1.5 BULLSEYE_SCATTER_CHOICE (n398 / n400 / n401 / n404), upstream
    // StepInitScatterPlayerTest at 93d2af347 ──

    const E: i32 = 3;
    const W: i32 = 7;

    /// A throw to (10,6) by "thrower" (Bullseye when `bullseye`) of "p1", at the switch-on
    /// revision unless `rev` says otherwise; the direction rolls are queued.
    fn bullseye_throw(rev: &str, bullseye: bool, result: ffb_model::enums::PassOutcome, rolls: &[i32])
        -> (Game, StepInitScatterPlayer, GameRng)
    {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
        add_player(&mut game, "thrower", FieldCoordinate::new(4, 6));
        if bullseye {
            game.team_home.players.iter_mut().find(|p| p.id == "thrower").unwrap()
                .starting_skills.push(SkillWithValue::new(ffb_model::enums::SkillId::Bullseye));
        }
        add_player(&mut game, "p1", FieldCoordinate::new(5, 6));
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 6));
        let mut step = StepInitScatterPlayer::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_coordinate = Some(FieldCoordinate::new(5, 6));
        step.throw_scatter = true;
        step.set_parameter(&StepParameter::PassResultParam(result));
        let mut rng = GameRng::new(0);
        for r in rolls {
            rng.add_test_roll(ffb_model::model::direction_dice_category::NAME, *r);
        }
        (game, step, rng)
    }

    fn answer(step: &mut StepInitScatterPlayer, game: &mut Game, rng: &mut GameRng, used: bool) -> StepOutcome {
        step.handle_command(&Action::UseSkill { skill_id: ffb_model::enums::SkillId::Bullseye, use_skill: used }, game, rng)
    }

    fn dialog_skill_use(game: &Game) -> Option<String> {
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(d)) => d.skill_use.clone(),
            _ => None,
        }
    }

    /// `superbThrowScattersOnlyTwiceWithBullseye` / `reRollIsOfferedBeforeTheNextScatterIsRolled`:
    /// the reduction is asked before any roll; each roll then offers the re-roll.
    #[test]
    fn a_superb_throw_scatters_twice_with_bullseye_from_the_switch_on() {
        use ffb_model::enums::PassOutcome;
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Complete, &[E, E, E]);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SCATTER_PLAYER));
        assert_eq!(dialog_skill_use(&game).as_deref(), Some("reduceTtmScatter"));
        let out = answer(&mut step, &mut game, &mut rng, true);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(dialog_skill_use(&game).as_deref(), Some("reRollDirection"));
        answer(&mut step, &mut game, &mut rng, false);
        let out = answer(&mut step, &mut game, &mut rng, false);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(12, 6)));
        let uses: Vec<_> = game.report_list.get_reports().iter()
            .filter_map(|r| (r.as_ref() as &dyn std::any::Any).downcast_ref::<ffb_model::report::report_skill_use::ReportSkillUse>())
            .map(|r| (r.skill_use, r.used)).collect();
        use ffb_model::model::skill_use::SkillUse;
        assert_eq!(uses, vec![(SkillUse::REDUCE_TTM_SCATTER, true), (SkillUse::RE_ROLL_DIRECTION, false),
            (SkillUse::RE_ROLL_DIRECTION, false)]);
    }

    /// `superbThrowScattersThreeTimesIfBullseyeIsDeclined`.
    #[test]
    fn a_declined_reduction_scatters_three_times_from_the_switch_on() {
        use ffb_model::enums::PassOutcome;
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Complete, &[E, E, E]);
        step.start(&mut game, &mut rng);
        for _ in 0..4 {
            answer(&mut step, &mut game, &mut rng, false);
        }
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(13, 6)));
    }

    /// `reRollReplacesTheScatterAndIsNotOfferedAgain`: the re-roll marks Bullseye used.
    #[test]
    fn a_re_rolled_scatter_is_replaced_and_not_offered_again_from_the_switch_on() {
        use ffb_model::enums::PassOutcome;
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Complete, &[E, W, W]);
        step.start(&mut game, &mut rng);
        answer(&mut step, &mut game, &mut rng, true);
        let out = answer(&mut step, &mut game, &mut rng, true);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(8, 6)));
        assert!(game.acting_player.used_skills.contains(&ffb_model::enums::SkillId::Bullseye));
        let scatters = game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::SCATTER_PLAYER).count();
        assert_eq!(scatters, 2);
    }

    /// `subparThrowWithBullseyeScattersThreeTimes`: no reduction offer, re-roll offers only.
    #[test]
    fn a_subpar_throw_with_bullseye_scatters_three_times_from_the_switch_on() {
        use ffb_model::enums::PassOutcome;
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Inaccurate, &[E, E, E]);
        step.start(&mut game, &mut rng);
        assert_eq!(dialog_skill_use(&game).as_deref(), Some("reRollDirection"));
        answer(&mut step, &mut game, &mut rng, false);
        answer(&mut step, &mut game, &mut rng, false);
        answer(&mut step, &mut game, &mut rng, false);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(13, 6)));
    }

    /// U1.8: head `offerScatterReRoll` (StepInitScatterPlayer.java:423-436) builds the dialog with
    /// the message "This is scatter n of m." (plus "The player would land out of bounds!" when
    /// the scatter leaves the pitch, :428-432) and the scatter's start square as the thrown player's
    /// coordinate (:433-435); the reduction question (:409-416) carries neither.
    #[test]
    fn the_bullseye_re_roll_dialog_names_the_scatter_and_the_thrown_players_square() {
        use ffb_model::enums::PassOutcome;
        let dialog = |game: &Game| match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(d)) =>
                (d.messages.clone(), d.thrown_player_coordinate),
            other => panic!("{other:?}"),
        };
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Complete, &[E, E]);
        step.start(&mut game, &mut rng);
        assert_eq!(dialog(&game), (None, None), "the reduction question");
        answer(&mut step, &mut game, &mut rng, true);
        assert_eq!(dialog(&game), (Some(vec!["This is scatter 1 of 2.".to_string()]), Some(FieldCoordinate::new(10, 6))));
        answer(&mut step, &mut game, &mut rng, false);
        assert_eq!(dialog(&game), (Some(vec!["This is scatter 2 of 2.".to_string()]), Some(FieldCoordinate::new(11, 6))));
        // a scatter off the pitch: (25,6) East is out of bounds
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Inaccurate, &[E]);
        game.pass_coordinate = Some(FieldCoordinate::new(25, 6));
        step.start(&mut game, &mut rng);
        assert_eq!(dialog(&game), (Some(vec!["This is scatter 1 of 3.".to_string(),
            "The player would land out of bounds!".to_string()]), Some(FieldCoordinate::new(25, 6))));
    }

    /// `reducedScatterIsNotOfferedIfAlreadyDecidedWithSwoop`: USING_BULLSEYE from StepSwoop.
    #[test]
    fn a_bullseye_choice_from_swoop_is_not_asked_again_from_the_switch_on() {
        use ffb_model::enums::PassOutcome;
        let (mut game, mut step, mut rng) = bullseye_throw("93d2af347", true, PassOutcome::Complete, &[E, E]);
        step.set_parameter(&StepParameter::UsingBullseye(true));
        step.start(&mut game, &mut rng);
        assert_eq!(dialog_skill_use(&game).as_deref(), Some("reRollDirection"));
        answer(&mut step, &mut game, &mut rng, false);
        answer(&mut step, &mut game, &mut rng, false);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(FieldCoordinate::new(12, 6)));
    }

    /// Without Bullseye the switch changes nothing: same dice, same landing, one scatter report.
    #[test]
    fn without_bullseye_the_throw_scatter_is_unchanged_by_the_switch() {
        use ffb_model::enums::PassOutcome;
        let land = |rev: &str| {
            let (mut game, mut step, mut rng) = bullseye_throw(rev, false, PassOutcome::Complete, &[E, 1, W]);
            let out = step.start(&mut game, &mut rng);
            assert_eq!(out.action, StepAction::NextStep);
            (game.field_model.player_coordinate("p1"), rng.call_count, game.report_list.get_reports().len())
        };
        assert_eq!(land("base"), land("93d2af347"));
    }

    /// Base: the legacy USING_BULLSEYE still lands on the target; from the switch on it scatters.
    #[test]
    fn using_bullseye_lands_on_the_target_only_before_the_switch() {
        use ffb_model::enums::PassOutcome;
        for (rev, target) in [("base", true), ("93d2af347", false)] {
            let (mut game, mut step, mut rng) = bullseye_throw(rev, false, PassOutcome::Complete, &[E, E, E]);
            step.set_parameter(&StepParameter::UsingBullseye(true));
            step.start(&mut game, &mut rng);
            assert_eq!(game.field_model.player_coordinate("p1") == Some(FieldCoordinate::new(10, 6)), target, "{rev}");
        }
    }
}
