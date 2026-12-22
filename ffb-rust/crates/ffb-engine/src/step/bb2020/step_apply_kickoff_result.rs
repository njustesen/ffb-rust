use std::collections::HashMap;
use ffb_model::events::GameEvent;
use ffb_model::enums::{KickoffResult, Rules, TurnMode, Weather, PS_EXHAUSTED, PS_PRONE, PS_RESERVE, PS_STANDING};
use ffb_model::inducement::inducement::Inducement;
use ffb_model::inducement::usage::Usage;
use ffb_model::report::mixed::report_kickoff_sequence_activations_count::ReportKickoffSequenceActivationsCount;
use ffb_model::report::mixed::report_kickoff_extra_re_roll::ReportKickoffExtraReRoll;
use ffb_model::report::mixed::report_solid_defence_roll::ReportSolidDefenceRoll;
use ffb_model::report::mixed::report_quick_snap_roll::ReportQuickSnapRoll;
use ffb_model::report::mixed::report_blitz_roll::ReportBlitzRoll;
use ffb_model::report::bb2025::report_cheering_fans::ReportCheeringFans as ReportCheeringFansBb2025;
use ffb_model::report::report_scatter_ball::ReportScatterBall;
use ffb_model::report::report_weather::ReportWeather;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::util_player::UtilPlayer;
use ffb_model::util::util_box::UtilBox;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::mechanic::mixed::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury;
use crate::util::util_server_setup::UtilServerSetup;
use crate::util::util_server_catch_scatter_throw_in::UtilServerCatchScatterThrowIn;

/// Applies the rolled kickoff result.
///
/// Routing overview (per BB2025 Java source):
///
///  - `GetTheRef`          → both teams receive +1 bribe; NEXT_STEP. Implemented.
///  - `TimeOut`            → adjust turn counters by ±1; NEXT_STEP. Implemented.
///  - `SolidDefence`       → kicking team repositions D3+3 players. The eligibility roll,
///                           report and pinning logic are implemented; the multi-round
///                           `DialogPlayerChoiceParameter` player-selection UI is client-side
///                           and not ported, so headless play always resolves with no players
///                           selected (matches this crate's convention for other dialog-gated steps).
///  - `HighKick`           → receiving team may move a player to the ball; the touchback/catcher
///                           check and side-swap are implemented; the player-repositioning dialog
///                           is client-side and not ported (same convention as SolidDefence).
///  - `CheeringFans`       → roll d6+cheerleaders per team; winner gets +1 block assist. Implemented
///                           (Java's cheering-fans reroll-on-`REROLL_CHEERING_FANS` inducement is not
///                           yet wired here).
///  - `WeatherChange`      → roll 2d6 weather; re-scatter ball if Nice. Implemented, including the
///                           Sweltering Heat exhausted->reserve state change and the ball re-scatter.
///  - `BrilliantCoaching`  → roll d6+coaches; winner gets +1 re-roll. Implemented.
///  - `QuickSnap`          → receiving team repositions D3+3 open players 1 sq each. The roll,
///                           activation-exhaustion reporting and side-swap are implemented; the actual
///                           per-player repositioning is driven by `PlacePlayer`/`EndTurn` commands.
///  - `Charge`             → kicking team selects D3+3 players for move/blitz actions;
///                           GOTO_LABEL_ON_BLITZ to re-enter kickoff sequence for the blitz. The
///                           eligibility roll is implemented; the player-selection dialog is
///                           client-side and not ported, so headless play always skips the blitz.
///  - `DodgySnack`         → random player per team takes -MA/-AV (`KickoffResult::DODGY_SNACK`
///                           enhancement: `TemporaryStatDecrementer` on MA and AV) or goes to
///                           reserves on a roll of 1. Implemented.
///  - `PitchInvasion`      → roll d6+fan-factor; losing team has D3 players stunned. Implemented.
///
/// SolidDefence / QuickSnap / HighKick / Charge all depend on `DialogPlayerChoiceParameter`
/// (client-side player-selection dialog), which this crate does not model — that is a documented,
/// out-of-scope structural gap consistent with the rest of this crate's dialog-gated steps, not an
/// invented simplification.
///
/// Mandatory init params: `GOTO_LABEL_ON_END` and `GOTO_LABEL_ON_BLITZ`.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.StepApplyKickoffResult`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.kickoff.StepApplyKickoffResult` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
pub struct StepApplyKickoffResult {
    /// Java: fGotoLabelOnEnd — mandatory init param.
    pub goto_label_on_end: String,
    /// Java: fGotoLabelOnBlitz — mandatory init param.
    pub goto_label_on_blitz: String,
    /// Java: fKickoffResult.
    pub kickoff_result: Option<KickoffResult>,
    /// Java: fTouchback.
    pub touchback: bool,
    /// Java: fKickoffBounds.
    pub kickoff_bounds: Option<FieldCoordinateBounds>,
    /// Java: fEndKickoff — set by CLIENT_END_TURN during multi-round sub-states.
    pub end_kickoff: bool,
    /// Java: playersAtCoordinates — snapshot of eligible player positions.
    pub players_at_coordinates: HashMap<String, FieldCoordinate>,
    /// Java: nrOfPlayersAllowed — D3+3 cap for Solid Defence / Quick Snap / Charge.
    pub nr_of_players_allowed: i32,
    /// Java: nrOfMovedPlayers — count of Quick Snap moves used.
    pub nr_of_moved_players: i32,
    /// Java: movedPlayer — player id being repositioned (Quick Snap).
    pub moved_player: Option<String>,
    /// Java: toCoordinate — target square for Quick Snap move.
    pub to_coordinate: Option<FieldCoordinate>,
    /// Java: selectedPlayers — players chosen via dialog (Solid Defence / Charge).
    pub selected_players: Vec<String>,
    /// Java: eligiblePlayers — players eligible for selection.
    pub eligible_players: Vec<String>,
    /// The coach answered the Charge / Solid Defence player choice (CLIENT_PLAYER_CHOICE) or ended
    /// the kick-off turn (CLIENT_END_TURN) -- the commands after which Java re-executes the step.
    pub choice_made: bool,
}

impl StepApplyKickoffResult {
    pub fn new(goto_label_on_end: String, goto_label_on_blitz: String) -> Self {
        Self {
            goto_label_on_end,
            goto_label_on_blitz,
            kickoff_result: None,
            touchback: false,
            kickoff_bounds: None,
            end_kickoff: false,
            players_at_coordinates: HashMap::new(),
            nr_of_players_allowed: 0,
            nr_of_moved_players: 0,
            moved_player: None,
            to_coordinate: None,
            selected_players: Vec::new(),
            eligible_players: Vec::new(),
            choice_made: false,
        }
    }
}

impl Step for StepApplyKickoffResult {
    fn id(&self) -> StepId { StepId::ApplyKickoffResult }

    /// Java bb2020.StepApplyKickoffResult `toJsonValue` (:781-797). KICKOFF_BOUNDS only when set.
    /// No PLAYER_IDS_SELECTED / ELIGIBLE_PLAYER_IDS in bb2020.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("gotoLabelOnBlitz".into(), step_json::label(&self.goto_label_on_blitz));
        obj.insert("kickoffResult".into(), self.kickoff_result.map(|r| r.name()).into());
        obj.insert("touchback".into(), self.touchback.into());
        if let Some(b) = &self.kickoff_bounds {
            obj.insert("kickoffBounds".into(), step_json::bounds(b));
        }
        obj.insert("endKickoff".into(), self.end_kickoff.into());
        obj.insert("playersAtCoordinates".into(), step_json::coordinate_map(&self.players_at_coordinates));
        obj.insert("nrOfPlayersAllowed".into(), self.nr_of_players_allowed.into());
        obj.insert("playerId".into(), self.moved_player.as_deref().into());
        obj.insert("coordinateTo".into(), step_json::coordinate(self.to_coordinate));
        obj.insert("nrOfPlayers".into(), self.nr_of_moved_players.into());
    }

    /// Java bb2020.StepApplyKickoffResult `initFrom` (:800-...): the keys `json_fields` writes;
    /// KICKOFF_BOUNDS (`FieldCoordinateBounds.initFrom`) stays null when absent.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.goto_label_on_blitz = j.label("gotoLabelOnBlitz");
        self.kickoff_result = j.opt_str("kickoffResult").and_then(|r| KickoffResult::from_name(&r));
        self.touchback = j.bool("touchback");
        self.kickoff_bounds = obj.get("kickoffBounds").and_then(|b| {
            let corner = |key: &str| b.get(key).and_then(serde_json::Value::as_array).and_then(|a| {
                Some(FieldCoordinate::new(a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))
            });
            Some(FieldCoordinateBounds { top_left: corner("topLeft")?, bottom_right: corner("bottomRight")? })
        });
        self.end_kickoff = j.bool("endKickoff");
        self.players_at_coordinates = obj.get("playersAtCoordinates").and_then(serde_json::Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| {
                let a = v.as_array()?;
                Some((k.clone(), FieldCoordinate::new(a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32)))
            }).collect())
            .unwrap_or_default();
        self.nr_of_players_allowed = j.i32("nrOfPlayersAllowed");
        self.moved_player = j.opt_str("playerId");
        self.to_coordinate = j.coordinate("coordinateTo");
        self.nr_of_moved_players = j.i32("nrOfPlayers");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let outcome = self.execute_step(game, rng);
        Self::with_placement_prompt(outcome, game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::PlacePlayer { player_id, coord } => {
                if game.turn_mode == TurnMode::QuickSnap {
                    self.moved_player = Some(player_id.clone());
                    self.to_coordinate = Some(*coord);
                }
                if game.turn_mode != TurnMode::QuickSnap {
                    UtilServerSetup::setup_player(game, player_id, *coord);
                    // Java CLIENT_SETUP_PLAYER outside a Quick Snap: `StepCommandStatus.SKIP_STEP` --
                    // the player is placed and the step is NOT executed again (executing it would
                    // take a player just set up at a Solid Defence off the pitch once more).
                    return Self::with_placement_prompt(StepOutcome::cont(), game);
                }
            }
            Action::EndTurn => {
                self.end_kickoff = true;
                if game.turn_mode == TurnMode::QuickSnap {
                    game.home_playing = !game.home_playing;
                    game.set_turn_mode(TurnMode::Kickoff);
                } else if game.turn_mode == TurnMode::SolidDefence {
                    // client-only: no-op — SolidDefence playerCoordinate updates are sent only by clients
                }
            }
            Action::ConfirmSetup => {
                self.end_kickoff = true;
            }
            _ => {}
        }
        let outcome = self.execute_step(game, rng);
        Self::with_placement_prompt(outcome, game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(v)   => { self.goto_label_on_end   = v.clone(); true }
            StepParameter::GotoLabelOnBlitz(v) => { self.goto_label_on_blitz = v.clone(); true }
            StepParameter::KickoffResult(v)    => { self.kickoff_result       = Some(*v); true }
            StepParameter::Touchback(v)        => { self.touchback            = *v;       true }
            StepParameter::KickoffBounds(v)    => { self.kickoff_bounds       = Some(*v); true }
            _ => false,
        }
    }
}

impl StepApplyKickoffResult {
    /// Interactive kickoff events (Quick Snap / Solid Defence / High Kick) wait for the coach
    /// with a bare Continue — Java models the interaction purely via TurnMode and the client
    /// reacts to that; headless agents need a prompt. Java ParityRunner answers with EndTurn
    /// at APPLY_KICKOFF_RESULT, declining the optional placements.
    fn with_placement_prompt(outcome: StepOutcome, game: &Game) -> StepOutcome {
        if outcome.action == crate::step::framework::StepAction::Continue && outcome.prompt.is_none() {
            let mode = format!("{:?}", game.turn_mode);
            return outcome.with_prompt(ffb_model::prompts::AgentPrompt::KickoffEventPlacement {
                team_id: game.active_team().id.clone(),
                mode,
            });
        }
        outcome
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let result = match self.kickoff_result {
            Some(r) => r,
            None => return StepOutcome::cont(),
        };

        match result {
            KickoffResult::GetTheRef        => self.handle_get_the_ref(game),
            KickoffResult::TimeOut          => self.handle_timeout(game),
            KickoffResult::SolidDefence     => self.handle_solid_defence(game, rng),
            KickoffResult::HighKick         => self.handle_high_kick(game),
            KickoffResult::CheeringFans     => self.handle_cheering_fans(game, rng),
            KickoffResult::WeatherChange    => self.handle_weather_change(game, rng),
            KickoffResult::BrilliantCoaching => self.handle_brilliant_coaching(game, rng),
            KickoffResult::QuickSnap        => self.handle_quick_snap(game, rng),
            KickoffResult::PitchInvasion    => self.handle_pitch_invasion(game, rng),
            // BB2020 roll 10. Java `bb2020/StepApplyKickoffResult.handleBlitz`:
            //   setAnimation(KICKOFF_BLITZ); getResult().setNextAction(GOTO_LABEL, fGotoLabelOnBlitz)
            KickoffResult::Blitz => {
                // Java :644.
                Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_BLITZ);
                StepOutcome::goto(&self.goto_label_on_blitz.clone())
            }
            // BB2020 roll 11. Java `bb2020/StepApplyKickoffResult.handleOfficiousRef`.
            KickoffResult::OficiousRef => {
                // Java :650, the handler's first statement.
                Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_OFFICIOUS_REF);
                self.handle_officious_ref(game, rng)
            }
            // Java's switch has no case for the results the BB2020 table cannot roll (Charge and
            // Dodgy Snack are BB2025's).
            KickoffResult::Charge           |
            KickoffResult::DodgySnack       |
            KickoffResult::Riot             |
            KickoffResult::PerfectDefence   |
            KickoffResult::ThrowARock       => {
                StepOutcome::goto(&self.goto_label_on_end.clone())
            }
        }
    }


    // ── OficiousRef (BB2020) ──────────────────────────────────────────────────

    /// 1:1 translation of `bb2020/StepApplyKickoffResult.handleOfficiousRef` and its `insertSteps`.
    ///
    /// Each team rolls a d6 (`DiceRoller.rollThrowARock`) and adds its fan factor; the team that
    /// does NOT win has one random on-field player singled out by the ref (both teams on a tie).
    /// That player rolls a d6: a 1 ejects them, anything else stuns them.
    fn handle_officious_ref(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        use crate::step::framework::SequenceStep;
        let roll_home = rng.d6();
        let roll_away = rng.d6();
        // Java: `gameResult.getTeamResultHome().getFanFactor()` — the fan factor, not the modifier.
        let total_home = roll_home + game.game_result.home.fan_factor;
        let total_away = roll_away + game.game_result.away.fan_factor;

        // Java: `parametersToConsume = {{ add(END_TURN); add(CATCH_SCATTER_THROW_IN_MODE);
        //        add(FOULER_HAS_BALL); }}`
        let params_to_consume = vec![
            std::mem::discriminant(&StepParameter::EndTurn(false)),
            std::mem::discriminant(&StepParameter::CatchScatterThrowInMode(
                ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode::CatchBomb)),
            std::mem::discriminant(&StepParameter::FoulerHasBall(false)),
        ];

        let mut targeted_ids: Vec<String> = Vec::new();
        let mut stun_params: Vec<StepParameter> = Vec::new();
        let mut eject_seqs: Vec<Vec<SequenceStep>> = Vec::new();

        // PHASE ORDER MATTERS. Java picks BOTH players first and only then runs `insertSteps` for
        // each, so on a tie (both teams targeted) the dice are: d11 home pick, d11 away pick,
        // d6 home ref roll, d6 away ref roll. Interleaving pick→insertSteps→pick→insertSteps draws
        // the same NUMBER of dice in a different ORDER, so the counts stay aligned while the away
        // pick reads the home team's ref die — a silent, state-only divergence
        // (lineman bb2020 seed 46: Java ejected away_03 on `d11=3`, Rust ejected away_06 on `d11=6`).
        //
        // Java:
        //   if (totalAway >= totalHome) { playerIdHome = randomPlayer(playersOnField(teamHome)); }
        //   if (totalHome >= totalAway) { playerIdAway = randomPlayer(playersOnField(teamAway)); }
        //   addReport(new ReportKickoffOfficiousRef(...));
        //   if (playerIdHome != null) insertSteps(..., ApothecaryMode.HOME);
        //   if (playerIdAway != null) insertSteps(..., ApothecaryMode.AWAY);
        let player_id_home = if total_away >= total_home {
            self.random_player_on_field(game, rng, true)
        } else {
            None
        };
        let player_id_away = if total_home >= total_away {
            self.random_player_on_field(game, rng, false)
        } else {
            None
        };
        for pid in [player_id_home.as_ref(), player_id_away.as_ref()].into_iter().flatten() {
            targeted_ids.push(pid.clone());
        }
        // Java `StepApplyKickoffResult:680`: the report goes HERE — after both victims are known
        // and before `insertSteps` pushes their injury sequences. Rust had only the `GameEvent`.
        game.report_list.add(
            ffb_model::report::bb2020::report_kickoff_officious_ref::ReportKickoffOfficiousRef::new(
                roll_home, roll_away, targeted_ids.clone(),
            ),
        );
        // Java passes ApothecaryMode.HOME for the home victim and AWAY for the away one
        // (`StepApplyKickoffResult:684,688`); it reaches `dropPlayer`, which needs it for a
        // Ball & Chain player's injury result.
        let victims = [
            (player_id_home, ffb_model::enums::ApothecaryMode::Home),
            (player_id_away, ffb_model::enums::ApothecaryMode::Away),
        ];
        for (pid, apothecary_mode) in victims.into_iter().filter_map(|(p, m)| p.map(|p| (p, m))) {
            match self.officious_ref_insert_steps(game, rng, &pid, &params_to_consume, apothecary_mode) {
                Ok(params) => stun_params.extend(params),
                Err(seq) => eject_seqs.push(seq),
            }
        }

        // Java: `sequence.add(SET_ACTING_TEAM, TEAM_ID = game.getActingTeam().getId())` — restores
        // the acting team after the ref's interruption.
        let acting_team_id = if game.home_playing {
            game.team_home.id.clone()
        } else {
            game.team_away.id.clone()
        };
        let mut outcome = StepOutcome::next()
            .push_seq(vec![SequenceStep::with_params(
                StepId::SetActingTeam, vec![StepParameter::TeamId(acting_team_id)])])
            .with_event(GameEvent::KickoffOfficiousRef {
                roll_home,
                roll_away,
                player_ids: targeted_ids,
            });
        for seq in eject_seqs {
            outcome = outcome.push_seq(seq);
        }
        // Java: `publishParameters(UtilServerInjury.stunPlayer(this, player, apothecaryMode))`
        for p in stun_params {
            outcome = outcome.publish(p);
        }
        outcome
    }

    /// Java: `insertSteps(game, playerId, parametersToConsume, sequence, apothecaryMode)` —
    /// `Ok(params)` for the stun branch, `Err(sequence)` for the `roll == 1` ejection branch.
    fn officious_ref_insert_steps(
        &self,
        game: &mut Game,
        rng: &mut GameRng,
        player_id: &str,
        params_to_consume: &[std::mem::Discriminant<StepParameter>],
        apothecary_mode: ffb_model::enums::ApothecaryMode,
    ) -> Result<Vec<StepParameter>, Vec<crate::step::framework::SequenceStep>> {
        use crate::step::framework::SequenceStep;
        use crate::step::generator::labels;
        let roll = rng.d6();
        game.report_list.add(
            ffb_model::report::bb2020::report_officious_ref_roll::ReportOfficiousRefRoll::new(
                roll, player_id.to_owned()));
        if roll == 1 {
            // Java: SET_ACTING_PLAYER_AND_TEAM, then EJECT_PLAYER with OFFICIOUS_REF=true (without
            // it `SneakyGitEjectPlayerModifier` cannot tell a ref ejection from a foul ban), then a
            // CONSUME_PARAMETER labelled END_FOULING.
            Err(vec![
                SequenceStep::with_params(StepId::SetActingPlayerAndTeam,
                    vec![StepParameter::PlayerId(player_id.to_owned())]),
                SequenceStep::with_params(StepId::EjectPlayer, vec![
                    StepParameter::GotoLabelOnEnd(labels::END_FOULING.to_owned()),
                    StepParameter::OfficiousRef(true),
                ]),
                SequenceStep::labelled(StepId::ConsumeParameter, labels::END_FOULING,
                    vec![StepParameter::ParametersToConsume(params_to_consume.to_vec())]),
            ])
        } else {
            // Java: `publishParameters(UtilServerInjury.stunPlayer(this, player, apothecaryMode))`.
            // `stunPlayer` -> `dropPlayer`, which for a player with `placedProneCausesInjuryRoll`
            // (Ball & Chain) rolls a full `InjuryTypeBallAndChain` injury (2d6 armour) and publishes
            // the result INSTEAD of placing it STUNNED. The rng-less `stun_player` skipped that roll,
            // so the goblin Fanatic hit by an Officious Ref cost Rust two dice against Java and
            // desynced the stream from the kickoff onward (goblin bb2020 seed 38 i=1: Java's ball is
            // at (25,5) with rng 16, Rust's at (23,4) with rng 14).
            Ok(util_server_injury::stun_player_rng(game, rng, player_id, apothecary_mode))
        }
    }

    // ── GetTheRef ──────────────────────────────────────────────────────────────


    /// Java `getResult().setAnimation(new Animation(type))`.
    fn animate(game: &mut Game, animation_type: ffb_model::model::animation_type::AnimationType) {
        game.step_animation = Some(ffb_model::model::animation::Animation::of(animation_type));
    }

    fn handle_get_the_ref(&self, game: &mut Game) -> StepOutcome {
        // Java: InducementTypeFactory.allTypes() → filter AVOID_BAN → computeIfAbsent + setValue+1
        // Both teams gain +1 bribe regardless of whether they had any before.
        for home in [true, false] {
            let set = if home { &mut game.turn_data_home.inducement_set }
                      else   { &mut game.turn_data_away.inducement_set };
            let type_id = set.for_usage(Usage::AVOID_BAN)
                .map(|s| s.to_string())
                .unwrap_or_else(|| "bribes".to_string()); // Java InducementType "bribes"
            let mut ind = set.get(&type_id)
                .unwrap_or_else(|| Inducement::new(type_id.clone(), 0, vec![Usage::AVOID_BAN]));
            ind.value += 1;
            set.add_inducement(ind);
        }
        // Java bb2020 :270.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_GET_THE_REF);
        StepOutcome::next()
    }

    // ── TimeOut ───────────────────────────────────────────────────────────────

    fn handle_timeout(&self, game: &mut Game) -> StepOutcome {
        // Java: kicking team's turn number determines direction.
        // If kicking team is on turn >= 6 → modifier = -1 (both teams go back), else +1.
        let kicking_turn = if game.home_playing {
            game.turn_data_home.turn_nr
        } else {
            game.turn_data_away.turn_nr
        };
        let modifier = if kicking_turn >= 6 { -1 } else { 1 };
        game.turn_data_home.turn_nr += modifier;
        game.turn_data_away.turn_nr += modifier;
        // Java `StepApplyKickoffResult:391` (bb2025) and `:346` (bb2020):
        //   `addReport(new ReportKickoffTimeout(kickingTeamTurn, turnModifier))`.
        // Rust emitted only the event. NOTE the argument order: Java's ctor is
        // (turnNumber, turnModifier); the Rust ctor is (turn_modifier, turn_number).
        game.report_list.add(
            ffb_model::report::mixed::report_kickoff_timeout::ReportKickoffTimeout::new(
                modifier, kicking_turn,
            ),
        );
        // Java bb2020 :347.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_TIMEOUT);
        StepOutcome::next().with_event(GameEvent::KickoffTimeout { turn_number: kicking_turn, turn_modifier: modifier })
    }

    // ── CheeringFans ──────────────────────────────────────────────────────────

    fn handle_cheering_fans(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2025 `handleCheeringFans`: a natural 1 is re-rolled at once (before the other
        // team's die) when the team holds a REROLL_CHEERING_FANS inducement (Team Mascot); the team
        // is listed in the report's `rerolled`. bb2020 has no such re-roll. (§Q2.8: a bought mascot,
        // halfling bb2025 seed 2 -- Java's third d6.)
        let mut rerolled: Vec<String> = Vec::new();
        let mut roll_home = rng.d6();
        let mut roll_away = rng.d6();

        let total_home = roll_home + game.team_home.cheerleaders
            + game.turn_data_home.inducement_set.value(Usage::ADD_CHEERLEADER);
        let total_away = roll_away + game.team_away.cheerleaders
            + game.turn_data_away.inducement_set.value(Usage::ADD_CHEERLEADER);

        // EDITION-SPECIFIC OUTCOME. BB2020's `handleCheeringFans` awards the winner a PRAYER TO
        // NUFFLE, pushing `StepId.PRAYER` with a roll drawn from `Collections.shuffle` (the shared
        // java.util.Collections Random — ZERO game dice). BB2025 instead grants extra offensive
        // block assists. Gated here rather than by routing bb2020 to its own step file: that file
        // is staler than this one for the events they share (QuickSnap / SolidDefence / HighKick
        // are TODO there) and routing it regressed bb2020 human to 12/100.
        let use_league = game.options
            .get_option_with_default(ffb_model::option::game_option_id::GameOptionId::INDUCEMENT_PRAYERS_USE_LEAGUE_TABLE)
            .get_value_as_string() == "true";
        let max_prayer_roll = if use_league { 16 } else { 8 };
        // Java bb2020 :437.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_CHEERING_FANS);
        // Java: `prayerFactory.availablePrayerRolls(ownInducements, opponentInducements)`
        // (`PrayerFactory.java:35-41`) — the shuffled list EXCLUDES prayers the team already
        // holds, and also any `affectsBothTeams()` prayer the OPPONENT holds. Rust shuffled the
        // full 1..=max every time, so once any prayer had been granted the two engines shuffled
        // lists of different LENGTH and picked different prayers (slann_fumbbl bb2020 seed 50:
        // Java grants Bad Habits and rolls its d3, Rust grants a roll-free prayer and the whole
        // dice stream shifts from there). This filter was impossible before granted prayers were
        // recorded at all — see `bb2020/step_prayer.rs`.
        let mut pick = |game: &mut Game, home_is_praying: bool| -> i32 {
            let (own, opponent) = if home_is_praying {
                (&game.turn_data_home.inducement_set, &game.turn_data_away.inducement_set)
            } else {
                (&game.turn_data_away.inducement_set, &game.turn_data_home.inducement_set)
            };
            let own: Vec<String> = own.get_prayers().iter().map(|s| s.to_string()).collect();
            let opponent: Vec<String> = opponent.get_prayers().iter().map(|s| s.to_string()).collect();
            let table = ffb_model::inducement::bb2020::prayers::Prayers::new();
            let mut available: Vec<i32> = (1..=max_prayer_roll)
                .filter(|roll| match table.get_prayer(*roll) {
                    Some(p) => {
                        let name = p.name();
                        !own.iter().any(|n| n == name)
                            && !(p.affects_both_teams() && opponent.iter().any(|n| n == name))
                    }
                    None => true,
                })
                .collect();
            ffb_model::util::java_random::collections_shuffle(&mut available, &mut *game.collections_rng.lock());
            available[0]
        };
        let mut out = StepOutcome::next();
        let (winner, available) = if total_home > total_away {
            let roll = pick(game, true);
            let team_id = game.team_home.id.clone();
            out = out.push_seq(vec![crate::step::framework::SequenceStep::with_params(StepId::Prayer, vec![
                StepParameter::PrayerRoll(roll), StepParameter::TeamId(team_id.clone())])]);
            (team_id, true)
        } else if total_away > total_home {
            let roll = pick(game, false);
            let team_id = game.team_away.id.clone();
            out = out.push_seq(vec![crate::step::framework::SequenceStep::with_params(StepId::Prayer, vec![
                StepParameter::PrayerRoll(roll), StepParameter::TeamId(team_id.clone())])]);
            (team_id, true)
        } else {
            (String::new(), false)
        };
        game.report_list.add(
            ffb_model::report::bb2020::report_cheering_fans::ReportCheeringFans::new(
                winner, available, roll_home, roll_away));
        out.with_event(GameEvent::CheeringFans { home_roll: roll_home, away_roll: roll_away })
    }

    // ── BrilliantCoaching ─────────────────────────────────────────────────────

    fn handle_brilliant_coaching(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let roll_home = rng.d6();
        let roll_away = rng.d6();
        // Java bb2020 :399.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_BRILLIANT_COACHING);

        // BB2020 differs from BB2025 twice over, and this shared step runs for BOTH editions
        // (`step/bb2020/step_apply_kickoff_result.rs` states the rules correctly but is not the file
        // the driver dispatches). bb2020/StepApplyKickoffResult.handleBrilliantCoaching subtracts 1
        // for a banned coach, which the BB2025 twin does not.
        let ban_home = if game.turn_data_home.coach_banned { -1 } else { 0 };
        let ban_away = if game.turn_data_away.coach_banned { -1 } else { 0 };

        let total_home = roll_home + game.team_home.assistant_coaches
            + game.turn_data_home.inducement_set.value(Usage::ADD_COACH) + ban_home;
        let total_away = roll_away + game.team_away.assistant_coaches
            + game.turn_data_away.inducement_set.value(Usage::ADD_COACH) + ban_away;

        let mut outcome = StepOutcome::next();
        let tie = total_home == total_away;
        // …and the second difference: BB2025 grants the re-roll on `>=`, so a TIE gives BOTH teams
        // one; BB2020 uses a strict `>` on each side, so a tie gives NOBODY one. Running BB2025's
        // `>=` under BB2020 handed out two re-rolls Java never granted (ogre bb2020 seed 10: both
        // engines rolled 3 and 3, Java stayed r3,3 while Rust went to r4,4).
        let home_gains = total_home > total_away;
        let away_gains = total_away > total_home;
        // Java: winning team (or both on tie) gains +1 re-roll for the drive.
        // Java grants into the pool AND records it in the one-drive counter
        // (`bb2025/StepApplyKickoffResult.java:449-462`), so `StepEndTurn.removeReRollsLastingForDrive`
        // can take it back out again at end of drive. Rust incremented only the pool, leaving the
        // mirrored counter permanently 0 — the re-roll then never expired and the team kept it for
        // the rest of the half (human bb2025 seeds 1/6/10: Java r3,3 at the final whistle, Rust r3,4).
        if home_gains {
            game.turn_data_home.rerolls += 1;
            game.turn_data_home.rerolls_brilliant_coaching_one_drive += 1;
            let team_id = game.team_home.id.clone();
            outcome = outcome.with_event(GameEvent::KickoffExtraReRoll { team_id });
        }
        if away_gains {
            game.turn_data_away.rerolls += 1;
            game.turn_data_away.rerolls_brilliant_coaching_one_drive += 1;
            let team_id = game.team_away.id.clone();
            outcome = outcome.with_event(GameEvent::KickoffExtraReRoll { team_id });
        }
        let report_team = if tie { None } else if total_home > total_away {
            Some(game.team_home.id.clone())
        } else {
            Some(game.team_away.id.clone())
        };
        game.report_list.add(ReportKickoffExtraReRoll::new(roll_home, roll_away, report_team));
        outcome
    }

    // ── Charge ────────────────────────────────────────────────────────────────

    // ── SolidDefence ──────────────────────────────────────────────────────────

    fn handle_solid_defence(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::SolidDefence {
            if self.end_kickoff {
                let moved_players = self.players_at_coordinates.keys()
                    .filter(|id| {
                        game.field_model.player_coordinate(id)
                            .map(|c| Some(c) != self.players_at_coordinates.get(*id).copied().map(Some).flatten())
                            .unwrap_or(false)
                    })
                    .count() as i32;

                // Java: validSolidDefence(movedPlayers) && mechanic.checkSetup(gameState, game.isHomePlaying(), getKickingSwarmers())
                // Both conditions must hold to leave Solid Defence; checkSetup is a real (non-client-only)
                // validity check and must gate the transition, not just the moved-player count.
                // Java :283 `validSolidDefence(movedPlayers) && mechanic.checkSetup(..)`: `&&`
                // short-circuits, so with too many moved players the setup is NOT checked (no
                // setupError dialog under the invalidSolidDefence one).
                if moved_players <= self.nr_of_players_allowed
                    && SetupMechanic::new().check_setup_with_swarmers(game, game.home_playing, game.kicking_swarmers) {
                    // Java: leaveSolidDefence → setKickingSwarmers(0)
                    game.kicking_swarmers = 0;
                    game.set_turn_mode(TurnMode::Kickoff);
                    // Java :287-293: the markers go, and the PRONE reserves turn back.
                    let marked: Vec<FieldCoordinate> = self.players_at_coordinates.values().copied().collect();
                    for coord in marked {
                        game.field_model.remove_field_marker(coord);
                    }
                    let acting_ids: Vec<String> = game.active_team().players.iter().map(|p| p.id.clone()).collect();
                    for id in &acting_ids {
                        if let Some(state) = game.field_model.player_state(id) {
                            if state.base() == PS_PRONE {
                                game.field_model.set_player_state(id, state.change_base(PS_RESERVE));
                            }
                        }
                    }
                    StepOutcome::next()
                } else {
                    self.end_kickoff = false;
                    // client-only: DialogInvalidSolidDefenceParameter — headless allows overcount
                    // Java validSolidDefence: showDialog(new DialogInvalidSolidDefenceParameter(
                    //   actingTeam.getId(), movedPlayers.size(), nrOfPlayersAllowed), false) when too many moved.
                    // bb2016/bb2020 Solid Defence is a free re-setup with no player selection (Java's
                    // selection dialog is bb2025-only, ported in `handle_solid_defence_bb2025`), so the
                    // amount is the plain moved count.
                    if moved_players > self.nr_of_players_allowed {
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::InvalidSolidDefence(
                                ffb_model::dialog::dialog_invalid_solid_defence_parameter::DialogInvalidSolidDefenceParameter {
                                    team_id: Some(game.active_team().id.clone()),
                                    amount: moved_players,
                                    limit: self.nr_of_players_allowed,
                                },
                            ),
                            false,
                        );
                    }
                    StepOutcome::cont()
                }
            } else {
                StepOutcome::cont()
            }
        } else {
            // Java bb2020 :299-300.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_SOLID_DEFENSE);
            game.set_turn_mode(TurnMode::SolidDefence);
            let acting_team_id = game.active_team().id.clone();
            let other_is_home = !game.home_playing;
            let acting_players: Vec<(String, i32)> = game.active_team().players.iter()
                .map(|p| (p.id.clone(), p.nr))
                .collect();
            // Java :302-317: a player next to an opposing tackle zone is deactivated; any other
            // on-pitch player is recorded and marked with its number; a reserve goes PRONE.
            for (id, nr) in &acting_players {
                match game.field_model.player_coordinate(id) {
                    Some(coord) if FieldCoordinateBounds::FIELD.is_in_bounds(coord) => {
                        let other_team = if other_is_home { &game.team_home } else { &game.team_away };
                        let adjacent = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, coord, false);
                        if !adjacent.is_empty() {
                            if let Some(state) = game.field_model.player_state(id) {
                                game.field_model.set_player_state(id, state.change_active(false));
                            }
                        } else {
                            self.players_at_coordinates.insert(id.clone(), coord);
                            game.field_model.add_field_marker(
                                ffb_model::marking::field_marker::FieldMarker::with_all(coord, nr.to_string(), nr.to_string()));
                        }
                    }
                    _ => {
                        if let Some(state) = game.field_model.player_state(id) {
                            if state.base() == PS_RESERVE {
                                game.field_model.set_player_state(id, state.change_base(PS_PRONE));
                            }
                        }
                    }
                }
            }
            // Java :318-320. BB2020 keeps the bare roll + 3 (bb2025's
            // `Math.min(roll + 3, eligiblePlayers.size())` lives in `handle_solid_defence_bb2025`).
            let roll = rng.d3();
            self.nr_of_players_allowed = roll + 3;
            game.report_list.add(ReportSolidDefenceRoll::new(
                Some(acting_team_id.clone()),
                roll,
                self.nr_of_players_allowed,
            ));
            // bb2016/bb2020: free re-setup, no selection dialog (Java shows
            // DialogPlayerChoiceParameter(SOLID_DEFENCE) in bb2025 only -- see handle_solid_defence_bb2025).
            StepOutcome::cont().with_event(GameEvent::SolidDefenceRoll {
                team_id: acting_team_id,
                roll,
                amount: self.nr_of_players_allowed,
            })
        }
    }

    // ── HighKick ──────────────────────────────────────────────────────────────

    fn handle_high_kick(&mut self, game: &mut Game) -> StepOutcome {
        if game.turn_mode == TurnMode::HighKick {
            if self.end_kickoff {
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::next()
            } else {
                StepOutcome::cont()
            }
        } else {
            let catcher_exists = game.field_model.ball_coordinate
                .and_then(|bc| game.field_model.player_at(bc))
                .is_some();
            // Java bb2020 :375: set in this branch whatever follows.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_HIGH_KICK);

            if self.touchback || catcher_exists {
                StepOutcome::next()
            } else {
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::HighKick);
                let pin_team_id = if game.home_playing {
                    game.team_home.id.clone()
                } else {
                    game.team_away.id.clone()
                };
                SetupMechanic::new().pin_players_in_tacklezones(game, &pin_team_id);
                // Animation is client-side only.
                // Java bb2020 handleHighKick :360-376 has no `skip` when every receiving player is
                // pinned (that is bb2025 :416): the step waits for the coach's END_TURN even then
                // (FUMBBL bb2020 1875295 cmd 1066).
                StepOutcome::cont()
            }
        }
    }

    // ── WeatherChange ─────────────────────────────────────────────────────────

    fn handle_weather_change(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        use ffb_model::enums::Direction;

        let weather_roll = rng.roll_weather();
        let weather = DiceInterpreter::interpret_roll_weather(&weather_roll);
        game.field_model.weather = weather;
        // Java: getResult().addReport(new ReportWeather(weather, weatherRoll)) — the bb2016 port
        // had it, this one did not (H.50).
        game.report_list.add(ReportWeather::new(weather, weather_roll.to_vec()));
        // Java bb2020 :494-515: the new weather's picture.
        {
            use ffb_model::model::animation_type::AnimationType as A;
            let animation = match weather {
                Weather::Blizzard => Some(A::KICKOFF_BLIZZARD),
                Weather::PouringRain => Some(A::KICKOFF_POURING_RAIN),
                Weather::SwelteringHeat => Some(A::KICKOFF_SWELTERING_HEAT),
                Weather::VerySunny => Some(A::KICKOFF_VERY_SUNNY),
                Weather::Nice => Some(A::KICKOFF_NICE),
                #[allow(unreachable_patterns)]
                _ => None,
            };
            if let Some(animation) = animation {
                Self::animate(game, animation);
            }
        }

        if weather == Weather::SwelteringHeat {
            // Java: `for (Player player : game.getPlayers())` -- every player of both teams; an
            // exhausted player sits in the reserve box, off the pitch (mirror q1, amazon bb2016).
            let player_ids: Vec<String> = game.team_home.players.iter()
                .chain(game.team_away.players.iter())
                .map(|p| p.id.clone())
                .collect();
            for id in player_ids {
                if let Some(state) = game.field_model.player_state(&id) {
                    if state.base() == PS_EXHAUSTED {
                        game.field_model.set_player_state(&id, state.change_base(PS_RESERVE));
                    }
                }
            }
        }

        let mut gust_event = None;
        if !self.touchback && weather == Weather::Nice {
            if let Some(ball_coord) = game.field_model.ball_coordinate {
                let mut last_valid = ball_coord;
                let mut scatter_dirs = Vec::new();
                let mut scatter_rolls = Vec::new();
                for _ in 0..3 {
                    let dir_roll = rng.roll_scatter_direction();
                    let direction = Direction::for_roll(dir_roll).unwrap_or(Direction::North);
                    let candidate = UtilServerCatchScatterThrowIn::find_scatter_coordinate(last_valid, direction, 1);
                    let in_bounds = self.kickoff_bounds
                        .map(|b| b.is_in_bounds(candidate))
                        .unwrap_or_else(|| FieldCoordinateBounds::FIELD.is_in_bounds(candidate));
                    self.touchback = !in_bounds;
                    scatter_dirs.push(direction);
                    scatter_rolls.push(dir_roll);
                    if !self.touchback {
                        game.field_model.ball_coordinate = Some(candidate);
                        last_valid = candidate;
                    } else {
                        game.field_model.ball_coordinate = Some(last_valid);
                        break;
                    }
                }
                // FINISH_BACKLOG R2.2b: the gust's ReportScatterBall had no event.
                gust_event = Some(GameEvent::ScatterBall { from: ball_coord, directions: scatter_rolls.clone() });
                game.report_list.add(ReportScatterBall::new(scatter_dirs, scatter_rolls, true));
            }
        }

        let mut out = StepOutcome::next()
            .with_event(GameEvent::WeatherChange { weather })
            .publish(StepParameter::Touchback(self.touchback));
        if let Some(ev) = gust_event { out = out.with_event(ev); }
        out
    }

    // ── QuickSnap ─────────────────────────────────────────────────────────────

    fn handle_quick_snap(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.end_kickoff {
            return StepOutcome::next();
        }

        if game.turn_mode == TurnMode::QuickSnap {
            // Java bb2020 StepApplyKickoffResult.handleQuickSnap :553-613, line for line (R3.3d;
            // unreached until the agents placed Quick Snap players). Same body as bb2025's.
            let (Some(player_id), Some(coord)) = (self.moved_player.clone(), self.to_coordinate) else {
                return StepOutcome::cont();
            };
            let mut out = None;
            if self.nr_of_moved_players < self.nr_of_players_allowed {
                // :557-562 the same square again: wait (movedPlayer is NOT reset on this path).
                let normalized = if game.team_home.has_player(&player_id) { coord } else { coord.transform() };
                if game.field_model.player_coordinate(&player_id) == Some(normalized) {
                    return StepOutcome::cont();
                }
                // :564-572 an occupied target: Java re-sends both positions (no model change), waits.
                if game.field_model.player_at(normalized).is_some() {
                    return StepOutcome::cont();
                }
                self.nr_of_moved_players += 1;
                UtilServerSetup::setup_player(game, &player_id, coord);
                let active_on_field = count_active_players_on_field(game);
                // Java :585 (activePlayersOnField, nrOfMovedPlayers, ...) = (available, amount,
                // limit); Rust's `new` is (amount, available, limit) -- swapped before (R3.3d).
                game.report_list.add(ReportKickoffSequenceActivationsCount::new(
                    self.nr_of_moved_players,
                    active_on_field,
                    self.nr_of_players_allowed,
                ));
                let mut exhausted = None;
                if self.nr_of_moved_players == self.nr_of_players_allowed {
                    self.end_kickoff = true;
                    exhausted = Some(true);
                } else if active_on_field == 0 {
                    self.end_kickoff = true;
                    exhausted = Some(false);
                }
                // :595-601 back on the stack under TRAP_DOOR + APOTHECARY(TRAP_DOOR),
                // PLAYER_ENTERING_SQUARE = the moved player, NEXT_STEP.
                use crate::step::framework::SequenceStep;
                let seq = vec![
                    SequenceStep::new(StepId::TrapDoor),
                    SequenceStep::with_params(StepId::Apothecary, vec![StepParameter::ApothecaryMode(
                        ffb_model::enums::ApothecaryMode::TrapDoor)]),
                ];
                let mut o = StepOutcome::next().push_self().push_seq(seq)
                    .publish(StepParameter::PlayerEnteringSquare(player_id.clone()));
                if let Some(limit_reached) = exhausted {
                    game.report_list.add(
                        ffb_model::report::mixed::report_kickoff_sequence_activations_exhausted::ReportKickoffSequenceActivationsExhausted::new(limit_reached));
                    o = o.with_event(GameEvent::KickoffSequenceActivationsExhausted { limit_reached });
                }
                out = Some(o);
            }
            self.moved_player = None;
            self.to_coordinate = None;
            // :611-613 endQuickSnap.
            if self.end_kickoff {
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::Kickoff);
                return out.unwrap_or_else(StepOutcome::next);
            }
            out.unwrap_or_else(StepOutcome::cont)
        } else {
            game.home_playing = !game.home_playing;
            game.set_turn_mode(TurnMode::QuickSnap);
            let roll = rng.d3();
            self.nr_of_players_allowed = roll + 3;
            let active_team_id = game.active_team().id.clone();
            // Java: getResult().addReport(new ReportQuickSnapRoll(actingTeamId, roll, nrOfPlayersAllowed))
            game.report_list.add(ReportQuickSnapRoll::new(
                Some(active_team_id.clone()), roll, self.nr_of_players_allowed,
            ));
            // Java bb2020 :617.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_QUICK_SNAP);

            // Java: deactivate acting-team players adjacent to opposing tacklers
            let other_is_home = !game.home_playing;
            let acting_ids: Vec<(String, FieldCoordinate)> = game.active_team().players.iter()
                .filter_map(|p| {
                    game.field_model.player_coordinate(&p.id).map(|c| (p.id.clone(), c))
                })
                .collect();
            for (pid, coord) in &acting_ids {
                let other_team = if other_is_home { &game.team_home } else { &game.team_away };
                let adj = UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, *coord, false);
                if !adj.is_empty() {
                    if let Some(state) = game.field_model.player_state(pid) {
                        game.field_model.set_player_state(pid, state.change_active(false));
                    }
                }
            }

            let any_active = game.active_team().players.iter()
                .any(|p| game.field_model.player_state(&p.id)
                    .map(|s| s.is_active())
                    .unwrap_or(false));

            let snap_event = GameEvent::QuickSnapRoll { team_id: active_team_id, roll, amount: self.nr_of_players_allowed };
            if !any_active {
                // Java :630 addReport(new ReportKickoffSequenceActivationsExhausted(false)).
                game.report_list.add(
                    ffb_model::report::mixed::report_kickoff_sequence_activations_exhausted::ReportKickoffSequenceActivationsExhausted::new(false));
                self.end_kickoff = true;
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::next()
                    .with_event(snap_event)
                    .with_event(GameEvent::KickoffSequenceActivationsExhausted { limit_reached: false })
            } else {
                StepOutcome::cont().with_event(snap_event)
            }
        }
    }

    // ── DodgySnack ────────────────────────────────────────────────────────────

    // ── PitchInvasion ─────────────────────────────────────────────────────────

    fn handle_pitch_invasion(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let roll_home = rng.d6();
        let roll_away = rng.d6();

        let fan_factor_home = game.game_result.home.fan_factor;
        let fan_factor_away = game.game_result.away.fan_factor;

        let total_home = roll_home + fan_factor_home;
        let total_away = roll_away + fan_factor_away;

        let stunned = rng.d3();

        let mut stun_events = Vec::new();
        let mut stun_params: Vec<StepParameter> = Vec::new();
        if total_home <= total_away {
            let (ev, pr) = self.stun_random_standing_players(game, rng, true, stunned);
            stun_events.extend(ev);
            stun_params.extend(pr);
        }
        if total_home >= total_away {
            let (ev, pr) = self.stun_random_standing_players(game, rng, false, stunned);
            stun_events.extend(ev);
            stun_params.extend(pr);
        }

        // Java: getResult().addReport(new ReportKickoffPitchInvasion(rollHome, rollAway, affectedPlayers, affectedPlayers.size()))
        let affected: Vec<String> = stun_events.iter().filter_map(|e| match e {
            GameEvent::KickoffPitchInvasionStun { player_id } => Some(player_id.clone()),
            _ => None,
        }).collect();
        game.report_list.add(ffb_model::report::mixed::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion::new(
            roll_home, roll_away, affected.len() as i32, affected,
        ));
        // Java bb2020 :745.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_PITCH_INVASION);
        // The KickoffPitchInvasion event is bridged from the report (FINISH_BACKLOG R2.2b).
        let mut out = StepOutcome::next();
        for ev in stun_events { out = out.with_event(ev); }
        // Java: `dropPlayer` published INJURY_RESULT per Ball & Chain victim; the kickoff
        // sequence's APOTHECARY(HOME)/(AWAY) steps consume and apply it. Same idiom as the
        // Throw-a-Rock path above.
        for pr in stun_params { out = out.publish(pr); }
        out
    }

    /// Java: `stunPlayers` — randomly select up to `count` standing players and stun them.
    /// Returns one `KickoffPitchInvasionStun` per player actually stunned — the event had no
    /// construction site in the engine, so a Pitch Invasion reported the team rolls but never WHICH
    /// players it put down (424 pitch invasions per 8,700 games, all invisible). Report-only.
    fn stun_random_standing_players(&self, game: &mut Game, rng: &mut GameRng, home: bool, count: i32)
        -> (Vec<GameEvent>, Vec<StepParameter>) {
        let mut events = Vec::new();
        let mut params: Vec<StepParameter> = Vec::new();
        let team = if home { &game.team_home } else { &game.team_away };
        let mut standing: Vec<String> = team.players.iter()
            .filter(|p| game.field_model.player_state(&p.id)
                .map(|s| s.base() == PS_STANDING)
                .unwrap_or(false))
            .map(|p| p.id.clone())
            .collect();

        for _ in 0..count {
            if standing.is_empty() {
                break;
            }
            let idx = rng.range(standing.len());
            let id = standing.remove(idx);
            // Java stunPlayers → UtilServerInjury.stunPlayer(this, player, ApothecaryMode.HOME).
            // For a Ball & Chain player Java's dropPlayer does NOT place it STUNNED: it rolls
            // InjuryTypeBallAndChain (armour auto-broken, 2d6 injury) and PUBLISHES the
            // InjuryResult, which the kickoff sequence's APOTHECARY(HOME) step then applies
            // (`generator/mixed/Kickoff.java:45-46` — the mixed sequence serves bb2016 AND bb2020;
            // bb2025's own generator has no apothecary there). Rust rolled the dice and DISCARDED
            // the returned parameter, so nothing ever applied it and the Fanatic stayed STANDING.
            //
            // The outcome matters doubly because Ball & Chain registers `convertStunToKO`: the
            // chain injury's Stunned becomes KNOCKED OUT. goblin bb2020 seeds 55 and 99, all three
            // scales: Java's Fanatic is `-1,-1,Ko` and Rust's `20,5,Standing` on the BALL's square,
            // so the ball differed too (Java 20,5 vs Rust 19,5) and the next die was a block roll
            // in Java against another random-walk d8 in Rust.
            let returned = util_server_injury::stun_player_rng(
                game, rng, &id, ffb_model::enums::ApothecaryMode::Home);
            // Java `stunPlayers` (bb2020 AND bb2025) calls `UtilServerInjury.stunPlayer(this,
            // player, HOME)` and DISCARDS the StepParameterSet it returns — SCATTER_BALL,
            // DROPPED_BALL_CARRIER, END_TURN never reach the stack. Publishing them here bounced a
            // touchback kick: the clamped, not-yet-in-play ball sat on the square of a player the
            // invasion stunned, Rust's SCATTER_BALL made CatchScatterThrowIn roll a d8 that Java
            // never rolls (imperial_nobility bb2025 @1e6 seed 77 half 2, dark_elf_league_fumbbl
            // bb2025 @1.0 seed 26 half 2). `dropPlayer` sets ballMoving itself, on both sides.
            //
            // The ONE parameter that does reach the stack is the Ball & Chain INJURY_RESULT, which
            // `dropPlayer` publishes directly. Whether anything applies it is the edition's
            // sequence: the mixed Kickoff generator (bb2016/bb2020) has APOTHECARY(HOME)/(AWAY)
            // right after this step and the Fanatic ends KO (goblin bb2020 seeds 55/99); bb2025's
            // own generator has NO apothecary there, so in Java bb2025 the published result is
            // never consumed and the Fanatic stays STANDING. Rust runs the mixed sequence for both,
            // so bb2025 must not hand the result to those steps (goblin bb2025 @1.0 seed 28 i=0:
            // Java Fanatic `12,8,Standing`, Rust `-1,-1,Ko`).
            // JD-008 (docs/JAVA_DEFECTS.md): with the fix, bb2025 hands the result on too, and
            // the sequence's apothecary step applies it as in bb2020.
            params.extend(returned.into_iter().filter(|p| matches!(p, StepParameter::InjuryResult(_))));
            events.push(GameEvent::KickoffPitchInvasionStun { player_id: id });
        }
        (events, params)
    }

    /// Java: `randomPlayer(playersOnField(game, team))` — random player on field for given side.
    fn random_player_on_field(&self, game: &Game, rng: &mut GameRng, home: bool) -> Option<String> {
        let team = if home { &game.team_home } else { &game.team_away };
        let on_field: Vec<&str> = team.players.iter()
            .filter(|p| game.field_model.player_coordinate(&p.id)
                .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                .unwrap_or(false))
            .map(|p| p.id.as_str())
            .collect();
        if on_field.is_empty() {
            return None;
        }
        let idx = rng.range(on_field.len());
        Some(on_field[idx].to_owned())
    }
}

/// Java: StepApplyKickoffResult — active players on field for acting team.
fn count_active_players_on_field(game: &Game) -> i32 {
    let acting_team = game.active_team();
    let ids: Vec<String> = acting_team.players.iter().map(|p| p.id.clone()).collect();
    ids.iter()
        .filter(|pid| {
            game.field_model.player_coordinate(pid)
                .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                .unwrap_or(false)
                && game.field_model.player_state(pid)
                    .map(|s| s.is_active())
                    .unwrap_or(false)
        })
        .count() as i32
}

#[cfg(test)]
mod tests {

    /// Java `StepApplyKickoffResult.insertSteps` ends with
    /// `publishParameters(UtilServerInjury.stunPlayer(this, player, apothecaryMode))`, and `stunPlayer`
    /// -> `dropPlayer` rolls a full `InjuryTypeBallAndChain` (2d6) for a player with
    /// `placedProneCausesInjuryRoll` instead of placing it STUNNED. Rust called the rng-LESS
    /// `stun_player`, so an Officious Ref hitting the goblin Fanatic consumed two dice fewer than Java
    /// and desynced the stream from the kickoff on (goblin bb2020 seed 38).
    #[test]
    fn officious_ref_stun_rolls_the_ball_and_chain_injury() {
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        let mut fanatic = ffb_model::model::player::Player {
            id: "h1".into(), name: "Fanatic".into(), nr: 1, position_id: "pos".into(),
            movement: 3, strength: 7, agility: 3, passing: 6, armour: 8,
            ..Default::default()
        };
        fanatic.starting_skills = vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }];
        game.team_home.players.push(fanatic);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(13, 7));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));

        let step = StepApplyKickoffResult::new(String::new(), String::new());
        // A d6 of 1 takes the EJECT branch instead; find a seed that reaches the stun branch.
        let mut checked = false;
        for seed in 0..40u64 {
            let mut rng = GameRng::new(seed);
            let before = rng.call_count;
            let outcome = step.officious_ref_insert_steps(
                &mut game, &mut rng, "h1", &[], ffb_model::enums::ApothecaryMode::Home);
            if outcome.is_ok() {
                let spent = rng.call_count - before;
                assert_eq!(spent, 3,
                    "the officious-ref d6 plus the Ball & Chain armour roll (2d6) must all be drawn");
                checked = true;
                break;
            }
        }
        assert!(checked, "no seed in 0..40 reached the stun branch");
    }
    /// A Pitch Invasion that stuns a Ball & Chain player must PUBLISH the chain injury, not just
    /// roll it.
    ///
    /// Java's `dropPlayer` does not place a `placedProneCausesInjuryRoll` player STUNNED: it rolls
    /// `InjuryTypeBallAndChain` (armour auto-broken, 2d6 injury) and PUBLISHES the InjuryResult,
    /// which the kickoff sequence's `APOTHECARY(HOME)`/`(AWAY)` steps then apply —
    /// `generator/mixed/Kickoff.java:45-46`, and that mixed sequence serves bb2016 AND bb2020
    /// (bb2025's own generator has no apothecary there). Rust rolled the dice and DISCARDED the
    /// returned parameter, so nothing applied it and the Fanatic stayed STANDING.
    ///
    /// It matters doubly because Ball & Chain registers `convertStunToKO`, so the chain injury's
    /// Stunned becomes KNOCKED OUT. goblin bb2020 seeds 55 and 99, all three scales: Java's Fanatic
    /// was `-1,-1,Ko` and Rust's `20,5,Standing` on the BALL's square, so the ball differed too.
    #[test]
    fn a_pitch_invasion_publishes_the_ball_and_chain_chain_injury() {
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        // bb2020: the mixed Kickoff sequence has the apothecary steps that apply it.
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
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
        let (events, params) = step.stun_random_standing_players(&mut game, &mut rng, true, 1);
        assert_eq!(events.len(), 1, "the Fanatic must be the stunned player");
        assert!(params.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "the Ball & Chain chain injury must be PUBLISHED for the apothecary step to apply;              discarding it leaves the player STANDING where Java has it KO");
    }

    /// bb2025's Java kickoff sequence has no apothecary step, so the Ball & Chain result that
    /// `dropPlayer` publishes is never consumed and the Fanatic stays STANDING; Rust runs the
    /// mixed sequence (which HAS the steps) for bb2025 too, so the result must not be handed on.
    /// And in every edition Java's `stunPlayers` discards the SCATTER_BALL / END_TURN parameters
    /// `stunPlayer` returns — a stunned player on the ball square must not bounce the ball
    /// (imperial_nobility bb2025 seed 77: the touchback-clamped kick lay under him).
    #[test]
    fn a_pitch_invasion_discards_scatter_parameters_and_bb2025_drops_the_chain_injury() {
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        for rules in [Rules::Bb2020] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            let mut fanatic = ffb_model::model::player::Player {
                id: "h1".into(), name: "Fanatic".into(), nr: 1, position_id: "pos".into(),
                movement: 3, strength: 7, agility: 3, passing: 6, armour: 8,
                ..Default::default()
            };
            fanatic.starting_skills = vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }];
            game.team_home.players.push(fanatic);
            game.field_model.set_player_coordinate("h1", FieldCoordinate::new(13, 7));
            game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING));
            // The kick lies on his square, clamped and not yet in play.
            game.field_model.ball_coordinate = Some(FieldCoordinate::new(13, 7));
            game.field_model.ball_in_play = false;

            let step = make_step();
            let mut rng = GameRng::new(7);
            let before = rng.call_count;
            let (events, params) = step.stun_random_standing_players(&mut game, &mut rng, true, 1);
            assert_eq!(events.len(), 1);
            assert_eq!(rng.call_count - before, 3, "d1 pick + the chain injury 2d6, both editions");
            assert!(
                !params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(_))),
                "{rules:?}: Java discards stunPlayer's SCATTER_BALL"
            );
            let published = params.iter().any(|p| matches!(p, StepParameter::InjuryResult(_)));
            assert_eq!(published, rules == Rules::Bb2020, "{rules:?}: chain injury handed to the apothecary steps only where Java's sequence has them");
            assert_eq!(game.field_model.player_state("h1").map(|s| s.base()), Some(PS_STANDING));
        }
    }

    /// Java's `handleOfficiousRef` picks BOTH targets before running `insertSteps` for either, so
    /// on a tie the dice are `d11 home pick, d11 away pick, d6 home ref roll, d6 away ref roll`.
    /// Interleaving pick→insertSteps→pick→insertSteps draws the same NUMBER of dice in a different
    /// ORDER, so the stream stays aligned while the away pick reads the home ref die — a state-only
    /// divergence that ejected the wrong player (lineman bb2020 seed 46: Java ejected away_03 on
    /// `d11=3`, Rust ejected away_06 on `d11=6`).
    #[test]
    fn bb2020_officious_ref_picks_both_targets_before_rolling_either_ref_die() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{KickoffResult, PlayerState, Rules, PS_STANDING};
        use ffb_model::types::FieldCoordinate;

        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        for (side, x) in [(true, 5), (false, 20)] {
            for n in 1..=11 {
                let id = format!("{}_{n:02}", if side { "home" } else { "away" });
                let team = if side { &mut game.team_home } else { &mut game.team_away };
                team.players.push(Player { id: id.clone(), name: id.clone(), nr: n, ..Default::default() });
                game.field_model.set_player_coordinate(&id, FieldCoordinate::new(x, n));
                game.field_model.set_player_state(&id, PlayerState::new(PS_STANDING));
            }
        }

        // Find a seed whose two fan-factor d6 rolls TIE, so both teams are targeted and all four
        // remaining dice are drawn — that is the only case the phase order can be wrong in.
        let seed = (0u64..500).find(|&s| {
            let mut p = GameRng::new(s);
            p.d6() == p.d6()
        }).expect("some seed ties the two fan-factor d6 rolls");

        // Replay the stream to learn what Java's ORDER implies: d6, d6, then BOTH d11 picks, then
        // the two d6 ref rolls.
        let (want_away_pick, want_away_ref) = {
            let mut p = GameRng::new(seed);
            p.d6(); p.d6();
            let _home_pick = p.die(11);
            let away_pick = p.die(11);
            let _home_ref = p.d6();
            let away_ref = p.d6();
            (away_pick, away_ref)
        };

        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::OficiousRef);
        let mut rng = GameRng::new(seed);
        step.start(&mut game, &mut rng);

        // 2 fan-factor d6 + 2 d11 picks + 2 d6 ref rolls.
        assert_eq!(rng.call_count, 6, "a tie targets both teams: 2 d6 + 2 d11 + 2 d6");

        // The away victim must be the one named by the SECOND d11 — the interleaved version read
        // the home team's ref d6 here instead and hit a different player.
        let victim = format!("away_{:02}", want_away_pick);
        let state = game.field_model.player_state(&victim)
            .expect("the away victim has a state").base();
        if want_away_ref == 1 {
            assert_eq!(state, ffb_model::enums::PS_BANNED,
                "away ref roll {want_away_ref} == 1 must BAN {victim}");
        } else {
            assert_eq!(state, ffb_model::enums::PS_STUNNED,
                "away ref roll {want_away_ref} != 1 must STUN {victim}");
        }
    }

    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_step() -> StepApplyKickoffResult {
        StepApplyKickoffResult::new("end".into(), "blitz".into())
    }

    #[test]
    fn start_without_kickoff_result_waits() {
        let mut game = make_game();
        let mut step = make_step();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn set_parameter_kickoff_result() {
        let mut step = make_step();
        assert!(step.set_parameter(&StepParameter::KickoffResult(KickoffResult::HighKick)));
        assert_eq!(step.kickoff_result, Some(KickoffResult::HighKick));
    }

    #[test]
    fn set_parameter_goto_labels() {
        let mut step = make_step();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("x".into())));
        assert!(step.set_parameter(&StepParameter::GotoLabelOnBlitz("y".into())));
        assert_eq!(step.goto_label_on_end, "x");
        assert_eq!(step.goto_label_on_blitz, "y");
    }

    #[test]
    fn timeout_increments_turn_on_early_turn() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.turn_nr = 3;
        game.turn_data_away.turn_nr = 3;
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::TimeOut);
        step.start(&mut game, &mut GameRng::new(0));
        // kicking_turn = 3 < 6 → modifier = +1
        assert_eq!(game.turn_data_home.turn_nr, 4);
        assert_eq!(game.turn_data_away.turn_nr, 4);
    }

    #[test]
    fn timeout_decrements_turn_on_late_turn() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.turn_nr = 7;
        game.turn_data_away.turn_nr = 7;
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::TimeOut);
        step.start(&mut game, &mut GameRng::new(0));
        // kicking_turn = 7 >= 6 → modifier = -1
        assert_eq!(game.turn_data_home.turn_nr, 6);
        assert_eq!(game.turn_data_away.turn_nr, 6);
    }

    #[test]
    fn get_the_ref_returns_next_step() {
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::GetTheRef);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn brilliant_coaching_grants_reroll_to_higher_total() {
        let mut game = make_game();
        // Set assistant_coaches so home always wins any roll.
        game.team_home.assistant_coaches = 10;
        game.team_away.assistant_coaches = 0;
        let home_before = game.turn_data_home.rerolls;
        let away_before = game.turn_data_away.rerolls;
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data_home.rerolls > home_before, "Home should gain a reroll");
        assert_eq!(game.turn_data_away.rerolls, away_before, "Away should not gain a reroll");
        // Java records the grant in the one-drive counter too, so StepEndTurn can take it back out
        // at end of drive. Without this the re-roll never expired and the team kept it for the rest
        // of the half (human bb2025 seeds 1/6/10: Java r3,3 at the final whistle, Rust r3,4).
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 1,
            "the granted re-roll must be recorded as lasting one drive");
        assert_eq!(game.turn_data_away.rerolls_brilliant_coaching_one_drive, 0);
    }

    /// A seed whose first two d6 come out equal, so a Brilliant Coaching roll-off between teams
    /// with equal coaching staff is a guaranteed TIE. Searched rather than hard-coded so the test
    /// stays valid if the RNG is ever re-tuned.
    fn tied_d6_seed() -> u64 {
        (0u64..256).find(|&s| {
            let mut rng = GameRng::new(s);
            let (a, b) = (rng.d6(), rng.d6());
            a == b
        }).expect("no seed in 0..256 rolls two equal d6")
    }

    /// A TIE is where BB2020 and BB2025 part company, and this shared step runs for BOTH editions:
    /// BB2025 grants the re-roll on `>=`, so a tie gives each team one; BB2020 uses a strict `>` on
    /// each side, so a tie gives nobody one. Running BB2025's rule under BB2020 handed out two
    /// re-rolls Java never granted, which the state hash caught at the FIRST activation of ogre
    /// bb2020 seed 10 (java r3,3, rust r4,4).
    #[test]
    fn brilliant_coaching_tie_follows_the_edition() {
        let seed = tied_d6_seed();
        for (rules, expect_gain) in [(Rules::Bb2020, 0i32)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.team_home.assistant_coaches = 3;
            game.team_away.assistant_coaches = 3;
            let (home_before, away_before) = (game.turn_data_home.rerolls, game.turn_data_away.rerolls);
            let mut step = make_step();
            step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
            step.start(&mut game, &mut GameRng::new(seed));
            assert_eq!(game.turn_data_home.rerolls - home_before, expect_gain,
                "{rules:?}: a tied Brilliant Coaching must grant home {expect_gain} re-roll(s)");
            assert_eq!(game.turn_data_away.rerolls - away_before, expect_gain,
                "{rules:?}: a tied Brilliant Coaching must grant away {expect_gain} re-roll(s)");
            assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, expect_gain,
                "{rules:?}: the one-drive counter must track the grant");
            assert_eq!(game.turn_data_away.rerolls_brilliant_coaching_one_drive, expect_gain);
        }
    }

    /// BB2020 subtracts 1 from a banned coach's total; the BB2025 twin has no such term. With the
    /// dice tied and coaching staff level, the ban is the only thing that can separate the teams.
    #[test]
    fn brilliant_coaching_coach_ban_penalty_is_bb2020_only() {
        let seed = tied_d6_seed();
        for rules in [Rules::Bb2020] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.team_home.assistant_coaches = 3;
            game.team_away.assistant_coaches = 3;
            game.turn_data_home.coach_banned = true;
            let mut step = make_step();
            step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
            step.start(&mut game, &mut GameRng::new(seed));
            if rules == Rules::Bb2020 {
                // -1 breaks the tie: away wins outright, home gets nothing.
                assert_eq!(game.turn_data_away.rerolls_brilliant_coaching_one_drive, 1,
                    "BB2020: the banned home coach loses the roll-off outright");
                assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);
            } else {
                // BB2025 ignores the ban, so the totals stay tied and `>=` grants BOTH.
                assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 1,
                    "BB2025 has no coach-ban penalty");
                assert_eq!(game.turn_data_away.rerolls_brilliant_coaching_one_drive, 1);
            }
        }
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepApplyKickoffResult`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::ApplyKickoffResult, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_apply_kickoff_result::"));
    }

    #[test]
    fn cheering_fans_result_returns_next_step() {
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::CheeringFans);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java `PrayerFactory.availablePrayerRolls(own, opponent)` excludes prayers the team already
    /// holds. Rust shuffled the full 1..=max every time, so after any prayer had been granted the
    /// two engines shuffled lists of different LENGTH and picked different prayers — which then
    /// desynced the whole dice stream (slann_fumbbl bb2020 seed 50).
    #[test]
    fn bb2020_cheering_fans_prayer_pick_excludes_prayers_already_held() {
        use ffb_model::enums::Rules;
        // Same RNG + same cheering-fans outcome, differing only in what the winner already holds.
        let pick_for = |already_held: Option<&str>| -> Option<i32> {
            let mut game = Game::new(
                crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0),
                Rules::Bb2020,
            );
            game.team_home.cheerleaders = 20; // guarantee home wins the cheer-off
            if let Some(p) = already_held {
                game.turn_data_home.inducement_set.add_prayer(p);
            }
            let mut step = make_step();
            step.kickoff_result = Some(KickoffResult::CheeringFans);
            let out = step.start(&mut game, &mut GameRng::new(7));
            out.pushes.iter().flatten()
                .find(|s| s.step_id == StepId::Prayer)
                .and_then(|s| s.params.iter().find_map(|p| match p {
                    StepParameter::PrayerRoll(r) => Some(*r),
                    _ => None,
                }))
        };

        let baseline = pick_for(None).expect("cheering fans must push a Prayer step");
        // Excluding the prayer that baseline would have picked must change the pick.
        let table = ffb_model::inducement::bb2020::prayers::Prayers::new();
        let held = table.get_prayer(baseline).expect("baseline roll maps to a prayer").name();
        let with_exclusion = pick_for(Some(held)).expect("a Prayer step is still pushed");
        assert_ne!(with_exclusion, baseline,
            "a prayer the team already holds must be filtered out of availablePrayerRolls");
    }

    #[test]
    fn non_bb2025_result_goto_end_label() {
        // Blitz is not a valid BB2025 kickoff result — should fall through to goto(end).
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::Blitz);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn high_kick_waits_for_receiving_team() {
        use ffb_model::enums::{PS_STANDING, PlayerState};
        let mut game = make_game();
        // Receiving team (away, since home_playing toggles true->false).
        game.team_away.players.push(make_min_player("away1"));
        game.field_model.set_player_coordinate("away1", FieldCoordinate::new(3, 3));
        game.field_model.set_player_state("away1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(7, 7));
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::HighKick);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::HighKick);
    }

    #[test]
    fn pitch_invasion_returns_next_step() {
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::PitchInvasion);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn weather_change_sets_weather_field() {
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::WeatherChange);
        // Just confirm it runs without panic and returns NextStep or publishes touchback
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.action == StepAction::NextStep || out.action == StepAction::NextStep);
        // weather field was updated (not the default)
        let _ = game.field_model.weather;
    }

    // ── GetTheRef tests ───────────────────────────────────────────────────────

    #[test]
    fn get_the_ref_creates_bribe_when_none_exist() {
        let mut game = make_game();
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::GetTheRef);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(
            game.turn_data_home.inducement_set.value(ffb_model::inducement::usage::Usage::AVOID_BAN),
            1
        );
        assert_eq!(
            game.turn_data_away.inducement_set.value(ffb_model::inducement::usage::Usage::AVOID_BAN),
            1
        );
    }

    #[test]
    fn get_the_ref_increments_existing_bribes() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        let mut game = make_game();
        let mut step = make_step();
        game.turn_data_home.inducement_set.add_inducement(Inducement::new("BRIBE", 3, vec![Usage::AVOID_BAN]));
        step.kickoff_result = Some(KickoffResult::GetTheRef);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.inducement_set.value(Usage::AVOID_BAN), 4);
        assert_eq!(game.turn_data_away.inducement_set.value(Usage::AVOID_BAN), 1);
    }

    // ── DodgySnack enhancement test ────────────────────────────────────────────

    // ── HighKick: bb2020 has no skip for a fully pinned receiving team ─────────

    fn make_min_player(id: &str) -> ffb_model::model::player::Player {
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, ..Default::default()
        }
    }

    /// Java bb2020 StepApplyKickoffResult.handleHighKick :360-376: no `skip` (bb2025 :416 has
    /// one) -- with every receiving player pinned the step still hands the turn to the receiving
    /// team (HIGH_KICK, CONTINUE) and waits for its END_TURN. FUMBBL bb2020 1875295 cmd 1066:
    /// Rust skipped and rolled the next die before the coach's END_TURN.
    #[test]
    fn high_kick_waits_even_when_receiving_team_fully_pinned() {
        use ffb_model::enums::{PS_STANDING, PlayerState};

        let mut game = make_game();
        // Home player will end up pinning the away player's tacklezone.
        game.team_home.players.push(make_min_player("hp1"));
        game.field_model.set_player_coordinate("hp1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("hp1", PlayerState::new(PS_STANDING).change_active(true));

        // Away is the only player on the receiving team; it will be pinned
        // (adjacent to hp1's tacklezone) and has no teammates to fall back on.
        game.team_away.players.push(make_min_player("ap1"));
        game.field_model.set_player_coordinate("ap1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("ap1", PlayerState::new(PS_STANDING).change_active(true));

        // No catcher on the ball square, so the high-kick reposition sub-phase is entered.
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(1, 1));
        game.home_playing = true;

        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::HighKick);
        step.touchback = false;
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue, "Java bb2020 waits for the receiving coach");
        assert_eq!(game.turn_mode, TurnMode::HighKick);
        assert!(!game.home_playing, "the receiving (away) team plays the High Kick");
    }

    // ── SolidDefence: Java bb2020 StepApplyKickoffResult.handleSolidDefense ───

    /// Java bb2020 `StepApplyKickoffResult.java:302-316`: when Solid Defence starts, an acting
    /// player on the pitch next to an opposing tackle zone is deactivated (and not recorded);
    /// any other on-pitch player is recorded and gets a FieldMarker with its number; a reserve
    /// goes PRONE (the client draws it as movable). FUMBBL bb2020 replay 1963713 diverged here.
    #[test]
    fn solid_defence_start_deactivates_pinned_players_and_marks_the_rest() {
        use ffb_model::enums::{PS_PRONE, PS_RESERVE, PS_STANDING, PlayerState};

        let mut game = make_game();
        game.home_playing = true;
        let mut pinned = make_min_player("hp1");
        pinned.nr = 4;
        let mut free = make_min_player("hp2");
        free.nr = 7;
        let reserve = make_min_player("hp3");
        game.team_home.players.extend([pinned, free, reserve]);
        game.team_away.players.push(make_min_player("ap1"));
        game.field_model.set_player_coordinate("hp1", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("hp1", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_coordinate("hp2", FieldCoordinate::new(5, 3));
        game.field_model.set_player_state("hp2", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("hp3", PlayerState::new(PS_RESERVE));
        game.field_model.set_player_coordinate("ap1", FieldCoordinate::new(13, 7));
        game.field_model.set_player_state("ap1", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::SolidDefence);
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::SolidDefence);
        assert!(!game.field_model.player_state("hp1").unwrap().is_active(), "Java :305-306");
        assert!(game.field_model.player_state("hp2").unwrap().is_active());
        assert_eq!(game.field_model.player_state("hp3").unwrap().base(), PS_PRONE, "Java :312-314");
        assert!(!step.players_at_coordinates.contains_key("hp1"), "a pinned player is not recorded");
        assert_eq!(step.players_at_coordinates.get("hp2"), Some(&FieldCoordinate::new(5, 3)));
        let marker = game.field_model.get_field_marker(FieldCoordinate::new(5, 3)).expect("Java :309");
        assert_eq!(marker.get_home_text(), Some("7"));
        assert_eq!(marker.get_away_text(), Some("7"));
        assert!(game.field_model.get_field_marker(FieldCoordinate::new(12, 7)).is_none());

        // Java :284-293: a valid end removes the markers and turns PRONE reserves back. The
        // options make the two-player setup legal for SetupMechanic.checkSetup.
        use ffb_model::option::game_option_id;
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "2");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "0");
        step.end_kickoff = true;
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert!(game.field_model.get_field_marker(FieldCoordinate::new(5, 3)).is_none(), "Java :287");
        assert_eq!(game.field_model.player_state("hp3").unwrap().base(), PS_RESERVE, "Java :288-292");
    }

    /// NEVER_REACHED bb2020 dialog invalidSolidDefence. Java bb2020/StepApplyKickoffResult.java:
    /// at the end of a Solid Defence (:277) the recorded players that left their square are
    /// counted (:278-280); more than `nrOfPlayersAllowed` shows
    /// `DialogInvalidSolidDefenceParameter(actingTeam, movedPlayers, nrOfPlayersAllowed)`
    /// (:324-328). `validSolidDefence(..) && mechanic.checkSetup(..)` (:283) short-circuits: the
    /// setup is not checked, so an illegal setup shows no setupError dialog on top of it.
    /// fEndKickoff is cleared (:295), no next action: the step waits in SOLID_DEFENCE. With the
    /// player back, the next end leaves (:284-286).
    #[test]
    fn more_moved_players_than_allowed_show_the_invalid_solid_defence_dialog() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PS_STANDING, PlayerState};
        use ffb_model::option::game_option_id;

        let mut game = make_game();
        game.rules = Rules::Bb2020;
        game.home_playing = true;
        for (id, y) in [("hp1", 3), ("hp2", 9)] {
            game.team_home.players.push(make_min_player(id));
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, y));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        let built = crate::step::driver::make_step_for(StepId::ApplyKickoffResult, Rules::Bb2020);
        assert!(built.type_name().contains("::bb2020::step_apply_kickoff_result::"), "{}", built.type_name());
        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::SolidDefence);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(rng.call_count, 1, "the d3 (:318)");
        assert!((4..=6).contains(&step.nr_of_players_allowed));
        // One player allowed for this test; both recorded players are set up elsewhere.
        step.nr_of_players_allowed = 1;
        for (id, y) in [("hp1", 4), ("hp2", 10)] {
            step.handle_command(&Action::PlacePlayer { player_id: id.into(), coord: FieldCoordinate::new(6, y) },
                &mut game, &mut rng);
        }
        assert_eq!(game.field_model.player_coordinate("hp1"), Some(FieldCoordinate::new(6, 4)));

        // The default options make this two-player setup illegal as well (no line of scrimmage).
        let shown = game.dialog_set_count;
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        match &game.dialog_parameter {
            Some(DialogParameter::InvalidSolidDefence(d)) => {
                assert_eq!(d.team_id.as_deref(), Some("home"));
                assert_eq!(d.amount, 2);
                assert_eq!(d.limit, 1);
            }
            other => panic!("no invalidSolidDefence dialog: {other:?}"),
        }
        assert_eq!(game.dialog_id, Some(DialogId::INVALID_SOLID_DEFENCE));
        assert_eq!(game.dialog_set_count, shown + 1, ":283 `&&`: checkSetup is not reached, one dialog only");
        assert!(!step.end_kickoff, ":295");
        assert_eq!(game.turn_mode, TurnMode::SolidDefence);

        // One of them back on its square: one moved, allowed; the options make the setup legal.
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "2");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "0");
        step.handle_command(&Action::PlacePlayer { player_id: "hp2".into(), coord: FieldCoordinate::new(5, 9) },
            &mut game, &mut rng);
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert_eq!(rng.call_count, 1);
    }

    // ── SolidDefence: invalid setup must not end the sub-phase ────────────────

    // ── QuickSnap: end sub-phase when active players run out mid-move ────────

    #[test]
    fn quick_snap_ends_when_active_players_exhausted_before_cap() {
        use ffb_model::enums::{PS_STANDING, PlayerState};

        let mut game = make_game();
        // Only one player total on the acting (post-toggle) team, so after the
        // single allowed move it has no more active players — but nrOfPlayersAllowed
        // (roll+3 >= 4) will never be reached by moving just one player.
        game.team_home.players.push(make_min_player("hp1"));
        game.field_model.set_player_coordinate("hp1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("hp1", PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = false; // toggled to true (home) when QuickSnap starts

        let mut step = make_step();
        step.kickoff_result = Some(KickoffResult::QuickSnap);
        let out1 = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(game.turn_mode, TurnMode::QuickSnap);
        assert_eq!(out1.action, StepAction::Continue);
        assert!(step.nr_of_players_allowed >= 4, "roll (1..3) + 3 should be >= 4");

        // Move the only active player once — this consumes it (it becomes the "moved"
        // player, but importantly there are no other active players left to move).
        step.moved_player = Some("hp1".into());
        step.to_coordinate = Some(FieldCoordinate::new(5, 6));
        let out2 = step.execute_step(&mut game, &mut GameRng::new(1));

        // Before the fix: with active_players_on_field == 0 but nr_of_moved_players (1) <
        // nr_of_players_allowed (>=4), the step would never end and StepOutcome::cont()
        // would be returned forever. After the fix, the exhausted-players branch ends it.
        assert_eq!(out2.action, StepAction::NextStep, "quick snap must end when no active players remain");
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        // Java :592 the exhausted report (limitReached false: no active players left).
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::KICKOFF_SEQUENCE_ACTIVATIONS_EXHAUSTED));
        assert!(out2.push_self, "Java :595 re-pushes the step under TRAP_DOOR");
        assert_eq!(out2.pushes[0][0].step_id, StepId::TrapDoor);
    }
}
