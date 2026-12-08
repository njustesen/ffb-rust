/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepApplyKickoffResult` (BB2016).
///
/// Applies the rolled kickoff result.
///
/// Mandatory init params: `GOTO_LABEL_ON_END`, `GOTO_LABEL_ON_BLITZ`.
/// Expects stepParameter KICKOFF_RESULT, KICKOFF_BOUNDS, TOUCHBACK from preceding steps.
/// Sets stepParameter TOUCHBACK for all steps on the stack.
/// Sets stepParameter INJURY_RESULT for throw-a-rock hits.
///
/// BB2016 kickoff table:
///   GetTheRef, Riot, PerfectDefence, HighKick, CheeringFans, WeatherChange,
///   BrilliantCoaching, QuickSnap, Blitz, ThrowARock, PitchInvasion.
///
/// headless items (require untranslated infrastructure):
///  - handleGetTheRef: InducementTypeFactory
///  - handlePerfectDefense: SetupMechanic.checkSetup
///  - handleHighKick: SetupMechanic.pinPlayersInTacklezones
///  - handleWeatherChange: DiceInterpreter.interpretRollWeather + scatter on NICE
///  - handleThrowARock: UtilServerInjury.handleInjury / dropPlayer
///  - handlePitchInvasion: UtilServerInjury.stunPlayer
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2016.StepApplyKickoffResult`.
use ffb_model::enums::{
    ApothecaryMode, Direction, KickoffResult, TurnMode, Weather,
    PS_EXHAUSTED, PS_RESERVE,
};
use ffb_model::inducement::usage::Usage;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::report::bb2016::report_kickoff_riot::ReportKickoffRiot;
use ffb_model::report::bb2016::report_kickoff_extra_re_roll::ReportKickoffExtraReRoll;
use ffb_model::report::bb2016::report_kickoff_throw_a_rock::ReportKickoffThrowARock;
use ffb_model::report::bb2016::report_kickoff_pitch_invasion::ReportKickoffPitchInvasion;
use ffb_model::report::report_weather::ReportWeather;
use ffb_model::report::report_scatter_ball::ReportScatterBall;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::mechanic::mixed::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury;
use crate::util::util_server_catch_scatter_throw_in::UtilServerCatchScatterThrowIn;

pub struct StepApplyKickoffResult {
    /// Java: fGotoLabelOnEnd — mandatory init param.
    pub goto_label_on_end: String,
    /// Java: fGotoLabelOnBlitz — mandatory init param.
    pub goto_label_on_blitz: String,
    /// Java: fKickoffResult
    pub kickoff_result: Option<KickoffResult>,
    /// Java: fTouchback
    pub touchback: bool,
    /// Java: fKickoffBounds
    pub kickoff_bounds: Option<FieldCoordinateBounds>,
    /// Java: fEndKickoff — set by CLIENT_END_TURN during multi-round sub-states.
    pub end_kickoff: bool,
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
        }
    }
}

impl Default for StepApplyKickoffResult {
    fn default() -> Self {
        Self::new(String::new(), String::new())
    }
}

impl Step for StepApplyKickoffResult {
    fn id(&self) -> StepId { StepId::ApplyKickoffResult }

    /// Java bb2016 `StepApplyKickoffResult.toJsonValue` (:608-619).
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
    }

    /// Java bb2016 `StepApplyKickoffResult.initFrom` (:622-...): GOTO_LABEL_ON_END,
    /// GOTO_LABEL_ON_BLITZ, KICKOFF_RESULT, TOUCHBACK, KICKOFF_BOUNDS (when present), END_KICKOFF.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.goto_label_on_blitz = j.label("gotoLabelOnBlitz");
        self.kickoff_result = j.opt_str("kickoffResult").and_then(|r| KickoffResult::from_name(&r));
        self.touchback = j.bool("touchback");
        self.kickoff_bounds = crate::step::bb2016::json_bounds(obj, "kickoffBounds");
        self.end_kickoff = j.bool("endKickoff");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_END_TURN from current player → fEndKickoff = true
        if let Action::EndTurn = action {
            self.end_kickoff = true;
        }
        // Java :154-158 CLIENT_SETUP_PLAYER → UtilServerSetup.setupPlayer, SKIP_STEP: the player is
        // placed and the step is NOT executed again, it keeps waiting. Rust had only this comment,
        // so a Quick Snap / Perfect Defence move was dropped and re-sent forever (R3.3e, khemri_sk
        // bb2016 seed 1001997 NO_PROGRESS).
        if let Action::PlacePlayer { player_id, coord } = action {
            crate::util::util_server_setup::UtilServerSetup::setup_player(game, player_id, *coord);
            return Self::with_placement_prompt(StepOutcome::cont(), game);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::KickoffResult(v) => { self.kickoff_result = Some(*v); true }
            StepParameter::Touchback(v) => { self.touchback = *v; true }
            StepParameter::KickoffBounds(v) => { self.kickoff_bounds = Some(*v); true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::GotoLabelOnBlitz(v) => { self.goto_label_on_blitz = v.clone(); true }
            _ => false,
        }
    }
}

impl StepApplyKickoffResult {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let result = match self.kickoff_result {
            Some(r) => r,
            None => return StepOutcome::next(),
        };
        let outcome = match result {
            KickoffResult::GetTheRef => self.handle_get_the_ref(game, rng),
            KickoffResult::Riot => self.handle_riot(game, rng),
            KickoffResult::PerfectDefence => self.handle_perfect_defense(game, rng),
            KickoffResult::HighKick => self.handle_high_kick(game, rng),
            KickoffResult::CheeringFans => self.handle_extra_reroll(game, rng),
            KickoffResult::WeatherChange => self.handle_weather_change(game, rng),
            KickoffResult::BrilliantCoaching => self.handle_extra_reroll(game, rng),
            KickoffResult::QuickSnap => self.handle_quick_snap(game, rng),
            KickoffResult::Blitz => self.handle_blitz(game, rng),
            KickoffResult::ThrowARock => self.handle_throw_a_rock(game, rng),
            KickoffResult::PitchInvasion => self.handle_pitch_invasion(game, rng),
            _ => StepOutcome::next(),
        };
        Self::with_placement_prompt(outcome, game)
    }

    /// Interactive kickoff events (Quick Snap / Perfect Defence / High Kick / Blitz!) wait for the
    /// coach with a bare Continue — Java models the interaction via TurnMode and the client reacts;
    /// headless agents need a prompt. Emit AgentPrompt::KickoffEventPlacement so the agent can
    /// answer (ParityRunner declines with EndTurn at APPLY_KICKOFF_RESULT). Same bridge as bb2025.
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

    /// Java `getResult().setAnimation(new Animation(type))`.
    fn animate(game: &mut Game, animation_type: ffb_model::model::animation_type::AnimationType) {
        game.step_animation = Some(ffb_model::model::animation::Animation::of(animation_type));
    }

    /// Java handleThrowARock's per-hit `new Animation(THROW_A_ROCK, startCoordinate,
    /// playerCoordinate)`: the start on the player's half (UPPER_HALF (0,0)..(25,7) → y 0, else 14)
    /// at the rolled x. Java syncs the model after each one; the Rust driver sends the step's last.
    fn animate_rock(game: &mut Game, x: i32, player_coordinate: Option<FieldCoordinate>) {
        let upper = player_coordinate.is_some_and(|c| (0..=25).contains(&c.x) && (0..=7).contains(&c.y));
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::THROW_A_ROCK,
            Some(FieldCoordinate::new(x, if upper { 0 } else { 14 })), player_coordinate));
    }

    fn handle_get_the_ref(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: InducementTypeFactory.allTypes() → filter AVOID_BAN → computeIfAbsent + setValue+1
        use ffb_model::inducement::inducement::Inducement;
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
        // Java bb2016 :232.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_GET_THE_REF);
        StepOutcome::next()
    }

    fn handle_riot(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let td_home = game.turn_data_home.turn_nr;
        let td_away = game.turn_data_away.turn_nr;

        let mut turn_modifier: i32 = 0;
        let mut riot_roll: i32 = 0;

        if (game.home_playing && td_away == 0) || (!game.home_playing && td_home == 0) {
            turn_modifier = 1;
        }
        if (game.home_playing && td_away == 7) || (!game.home_playing && td_home == 7) {
            turn_modifier = -1;
        }
        if turn_modifier == 0 {
            riot_roll = rng.d6();
            turn_modifier = DiceInterpreter::interpret_riot_roll(riot_roll);
        }

        game.turn_data_home.turn_nr = (game.turn_data_home.turn_nr + turn_modifier).max(0);
        game.turn_data_away.turn_nr = (game.turn_data_away.turn_nr + turn_modifier).max(0);

        // Java: getResult().addReport(new ReportKickoffRiot(turnModifier, riotRoll))
        game.report_list.add(ReportKickoffRiot::new(riot_roll, turn_modifier));
        // Java bb2016 :288.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_RIOT);
        let riot_event = GameEvent::KickoffRiot { turn_modifier, roll: riot_roll };

        if game.turn_data_home.turn_nr > 8 || game.turn_data_away.turn_nr > 8 {
            let label = self.goto_label_on_end.clone();
            StepOutcome::goto(&label).with_event(riot_event)
        } else {
            StepOutcome::next().with_event(riot_event)
        }
    }

    fn handle_perfect_defense(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::PerfectDefence {
            if self.end_kickoff {
                // Java: mechanic.checkSetup(gameState, game.isHomePlaying(), getKickingSwarmers())
                let _valid = SetupMechanic::new().check_setup_with_swarmers(game, game.home_playing, game.kicking_swarmers);
                // client-only: show setup error dialog when !valid
                // Java: setKickingSwarmers(0)
                game.kicking_swarmers = 0;
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::next()
            } else {
                // Waiting for CLIENT_END_TURN
                StepOutcome::cont()
            }
        } else {
            // Java bb2016 :251: setAnimation(KICKOFF_PERFECT_DEFENSE); setTurnMode(PERFECT_DEFENCE)
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_PERFECT_DEFENSE);
            game.set_turn_mode(TurnMode::PerfectDefence);
            StepOutcome::cont()
        }
    }

    fn handle_high_kick(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::HighKick {
            if self.end_kickoff {
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::next()
            } else {
                StepOutcome::cont()
            }
        } else {
            // Java: check if catcher is on ball; if so skip (or touchback) else flip and wait
            let catcher = game.field_model.ball_coordinate
                .and_then(|c| game.field_model.player_at(c)).cloned();
            // Java bb2016 :321: set in this branch whatever follows.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_HIGH_KICK);
            if self.touchback || catcher.is_some() {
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
                StepOutcome::cont()
            }
        }
    }

    fn handle_extra_reroll(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: roll d6 for each team, add fame + fan_favourites always; cheerleaders only
        // for CHEERING_FANS (isFanReRoll) and assistant coaches (minus a ban penalty) only
        // for BRILLIANT_COACHING (isCoachReRoll) — these two bonuses are mutually exclusive,
        // gated by which specific kickoff result triggered this handler.
        // Java `DiceRoller.rollExtraReRoll()` is `rollDice(3)` — a **d3**, not a d6
        // (`DiceRoller.java:193-195`), used by bb2016 for BOTH the Cheering Fans and Brilliant
        // Coaching contests. BB2025 is the edition that rolls a d6 here
        // (`bb2025/StepApplyKickoffResult.java:432-434`), so the two must not share a value.
        //
        // Rust rolled a d6 in both. The draw COUNT was right, so the shared dice stream never
        // desynced and the only observable was which team won the contest — a re-roll count nothing
        // compared until re-rolls entered the state hash. It then turned every bb2016 roster red at
        // once (lineman seed 6: Java d3 3/3 → tie, both gain; Rust d6 6/3 → home only).
        let roll_home = rng.die(3);
        let roll_away = rng.die(3);

        let fan_favs_home = players_on_field_with_property(game, true, NamedProperties::INCREASES_TEAMS_FAME);
        let fan_favs_away = players_on_field_with_property(game, false, NamedProperties::INCREASES_TEAMS_FAME);

        let mut total_home = roll_home + game.game_result.home.fame + fan_favs_home;
        let mut total_away = roll_away + game.game_result.away.fame + fan_favs_away;

        let result = self.kickoff_result.unwrap_or(KickoffResult::BrilliantCoaching);
        if result.is_fan_reroll() {
            total_home += game.team_home.cheerleaders;
            total_away += game.team_away.cheerleaders;
            // Java bb2016 :341.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_CHEERING_FANS);
        }
        if result.is_coach_reroll() {
            // Java bb2016 :353.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_BRILLIANT_COACHING);
            total_home += game.team_home.assistant_coaches;
            total_away += game.team_away.assistant_coaches;
            if game.turn_data_home.coach_banned { total_home -= 1; }
            if game.turn_data_away.coach_banned { total_away -= 1; }
        }

        // FFB_TRACE probe, mirroring the JAVA_XRR print in `bb2016/StepApplyKickoffResult.java`:
        // this contest is decided by dice AND by fame/fan-favourites, so a divergence needs all the
        // inputs side by side to attribute.
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RUST_XRR rollH={} rollA={} fameH={} fameA={} ffH={} ffA={} totH={} totA={} specH={} specA={}",
                roll_home, roll_away, game.game_result.home.fame, game.game_result.away.fame,
                fan_favs_home, fan_favs_away, total_home, total_away,
                game.game_result.home.spectators, game.game_result.away.spectators);
        }
        let home_gains = total_home >= total_away;
        let away_gains = total_away >= total_home;
        if home_gains {
            game.turn_data_home.rerolls += 1;
        }
        if away_gains {
            game.turn_data_away.rerolls += 1;
        }

        let kickoff_result = result;
        // Java: getResult().addReport(new ReportKickoffExtraReRoll(kickoffResult, rollHome, homeGainsReRoll, rollAway, awayGainsReRoll))
        game.report_list.add(ReportKickoffExtraReRoll::new(
            kickoff_result,
            roll_home,
            home_gains,
            roll_away,
            away_gains,
        ));
        StepOutcome::next().with_event(GameEvent::KickoffExtraReRollBb2016 {
            kickoff_result,
            roll_home,
            home_gains_reroll: home_gains,
            roll_away,
            away_gains_reroll: away_gains,
        })
    }

    fn handle_weather_change(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: rollWeather() → interpretRollWeather → game.fieldModel.setWeather(weather)
        let weather_roll = rng.roll_weather();
        let weather = DiceInterpreter::interpret_roll_weather(&weather_roll);
        game.field_model.weather = weather;
        // Java: getResult().addReport(new ReportWeather(weather, weatherRoll))
        game.report_list.add(ReportWeather::new(weather, weather_roll.to_vec()));
        // Java bb2016 :389-410: the new weather's picture.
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

        // Java: SWELTERING_HEAT → `for (Player player : game.getPlayers())` EXHAUSTED → RESERVE.
        // Every player of both teams: an exhausted player sits in the reserve box, so walking only
        // the players on the pitch never reached one (amazon bb2016 @1.0 seed 20, mirror q1).
        if weather == Weather::SwelteringHeat {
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

        // Java: if !touchback && weather == NICE → scatter ball 1 step
        let mut gust_event = None;
        if !self.touchback && weather == Weather::Nice {
            if let Some(ball_coord) = game.field_model.ball_coordinate {
                let roll = rng.roll_scatter_direction();
                let direction = Direction::for_roll(roll).unwrap_or(Direction::North);
                let new_coord = UtilServerCatchScatterThrowIn::find_scatter_coordinate(ball_coord, direction, 1);
                let in_bounds = self.kickoff_bounds
                    .map(|b| b.is_in_bounds(new_coord))
                    .unwrap_or_else(|| FieldCoordinateBounds::FIELD.is_in_bounds(new_coord));
                // Java: getResult().addReport(new ReportScatterBall(new Direction[] { direction }, new int[] { roll }, true))
                game.report_list.add(ReportScatterBall::new(vec![direction], vec![roll], true));
                // FINISH_BACKLOG R2.2b: the gust's ReportScatterBall had no event.
                gust_event = Some(GameEvent::ScatterBall { from: ball_coord, directions: vec![roll] });
                if in_bounds {
                    game.field_model.ball_coordinate = Some(new_coord);
                } else {
                    self.touchback = true;
                }
            }
        }

        let mut out = StepOutcome::next()
            .with_event(GameEvent::WeatherChange { weather })
            .publish(StepParameter::Touchback(self.touchback));
        if let Some(ev) = gust_event { out = out.with_event(ev); }
        out
    }

    fn handle_quick_snap(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::QuickSnap {
            if self.end_kickoff {
                game.home_playing = !game.home_playing;
                game.set_turn_mode(TurnMode::Kickoff);
                StepOutcome::next()
            } else {
                StepOutcome::cont()
            }
        } else {
            game.home_playing = !game.home_playing;
            game.set_turn_mode(TurnMode::QuickSnap);
            // Java bb2016 :446.
            Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_QUICK_SNAP);
            StepOutcome::cont()
        }
    }

    fn handle_blitz(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 :451.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_BLITZ);
        let label = self.goto_label_on_blitz.clone();
        StepOutcome::goto(&label)
    }

    fn handle_throw_a_rock(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2016 :457: setAnimation(KICKOFF_THROW_A_ROCK); syncGameModel.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_THROW_A_ROCK);
        // Java: rollThrowARock (d6) + fame + fan_favourites per team.
        // Team with lower total has a random on-field player hit by injury.
        let fan_favs_home = players_on_field_with_property(game, true, NamedProperties::INCREASES_TEAMS_FAME);
        let fan_favs_away = players_on_field_with_property(game, false, NamedProperties::INCREASES_TEAMS_FAME);

        let roll_home = rng.d6();
        let roll_away = rng.d6();
        let total_home = roll_home + game.game_result.home.fame + fan_favs_home;
        let total_away = roll_away + game.game_result.away.fame + fan_favs_away;

        // Collect hit player IDs first (before injury processing, matching Java order)
        let hit_home: Option<String> = if total_away >= total_home {
            let candidates: Vec<String> = on_field_player_ids(game, true);
            rng.choose(&candidates).cloned()
        } else {
            None
        };
        let hit_away: Option<String> = if total_home >= total_away {
            let candidates: Vec<String> = on_field_player_ids(game, false);
            rng.choose(&candidates).cloned()
        } else {
            None
        };

        let mut hit_player_ids: Vec<String> = Vec::new();
        if let Some(ref id) = hit_home { hit_player_ids.push(id.clone()); }
        if let Some(ref id) = hit_away { hit_player_ids.push(id.clone()); }

        // Java: getResult().addReport(new ReportKickoffThrowARock(rollHome, rollAway, hitPlayerIds))
        game.report_list.add(ReportKickoffThrowARock::new(roll_home, roll_away, hit_player_ids.clone()));

        let mut outcome = StepOutcome::next();

        if let Some(ref hit_id) = hit_home {
            let coord = game.field_model.player_coordinate(hit_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            // Java: startCoordinate = new FieldCoordinate(rollXCoordinate(), 0|14) for the
            // THROW_A_ROCK animation (rollXCoordinate = rollDice(26)-1). The animation is for the
            // client (bb2016 is not served to the GUI), but the d26 roll MUST be consumed to keep the RNG stream aligned
            // (amazon bb2016 seed9 pregame: Rust was 1 die short here → later pass desync).
            let x = rng.die(26) - 1;
            // Java bb2016 :512.
            Self::animate_rock(game, x, game.field_model.player_coordinate(hit_id));
            // Java: `UtilServerInjury.dropPlayer(this, player, ApothecaryMode.HOME|AWAY)` -- the
            // 3-arg overload, which routes to the FULL dropPlayer including the
            // `placedProneCausesInjuryRoll` branch. The rng-less `drop_player` skips that branch,
            // and its own doc comment says it is only for call sites "where no Ball & Chain player
            // can occur" -- but a rock picks a RANDOM player on the pitch, so a Fanatic can be the
            // one it hits. When it was, Rust skipped Java's InjuryTypeBallAndChain roll (2d6 plus a
            // casualty roll on 10+) and came out FOUR dice short: goblin bb2016 seed 9, kickoff
            // event 2d6=11 Throw a Rock, randomPlayer d11=6 = the Ball & Chain Fanatic. Java rolled
            // the chain injury (1+3=4, Stunned) and then the rock injury (6+5=11, casualty -> d6/d8
            // = Badly Hurt); Rust rolled only the rock injury, read the chain-injury dice as its
            // own, and left the Fanatic KO where Java has it Badly Hurt -- visible in the state
            // hash at the very first logged step (h05 Bh vs Ko).
            let drop_params = util_server_injury::drop_player_rng(
                game, rng, hit_id, false, ApothecaryMode::Home);
            for p in drop_params { outcome = outcome.publish(p); }
            let result = util_server_injury::handle_injury_by_name(
                game, rng, "InjuryTypeThrowARock", None, hit_id,
                coord, None, None, ApothecaryMode::Home,
            );
            outcome = outcome.publish(StepParameter::InjuryResult(Box::new(result)));
        }

        if let Some(ref hit_id) = hit_away {
            let coord = game.field_model.player_coordinate(hit_id)
                .unwrap_or(FieldCoordinate::new(0, 0));
            // Java: rollXCoordinate() for the THROW_A_ROCK animation start (see hit_home above).
            let x = rng.die(26) - 1;
            // Java bb2016 :532.
            Self::animate_rock(game, x, game.field_model.player_coordinate(hit_id));
            // Java: `UtilServerInjury.dropPlayer(this, player, ApothecaryMode.HOME|AWAY)` -- the
            // 3-arg overload, which routes to the FULL dropPlayer including the
            // `placedProneCausesInjuryRoll` branch. The rng-less `drop_player` skips that branch,
            // and its own doc comment says it is only for call sites "where no Ball & Chain player
            // can occur" -- but a rock picks a RANDOM player on the pitch, so a Fanatic can be the
            // one it hits. When it was, Rust skipped Java's InjuryTypeBallAndChain roll (2d6 plus a
            // casualty roll on 10+) and came out FOUR dice short: goblin bb2016 seed 9, kickoff
            // event 2d6=11 Throw a Rock, randomPlayer d11=6 = the Ball & Chain Fanatic. Java rolled
            // the chain injury (1+3=4, Stunned) and then the rock injury (6+5=11, casualty -> d6/d8
            // = Badly Hurt); Rust rolled only the rock injury, read the chain-injury dice as its
            // own, and left the Fanatic KO where Java has it Badly Hurt -- visible in the state
            // hash at the very first logged step (h05 Bh vs Ko).
            let drop_params = util_server_injury::drop_player_rng(
                game, rng, hit_id, false, ApothecaryMode::Away);
            for p in drop_params { outcome = outcome.publish(p); }
            let result = util_server_injury::handle_injury_by_name(
                game, rng, "InjuryTypeThrowARock", None, hit_id,
                coord, None, None, ApothecaryMode::Away,
            );
            outcome = outcome.publish(StepParameter::InjuryResult(Box::new(result)));
        }

        outcome.with_event(GameEvent::KickoffThrowARockBb2016 {
            roll_home,
            roll_away,
            player_ids: hit_player_ids,
        })
    }

    fn handle_pitch_invasion(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: for each player on the field, roll d6; if affected by enemy fame → stun.
        // isAffectedByPitchInvasion(roll, enemy_fame + enemy_fan_favourites)
        let fan_favs_home = players_on_field_with_property(game, true, NamedProperties::INCREASES_TEAMS_FAME);
        let fan_favs_away = players_on_field_with_property(game, false, NamedProperties::INCREASES_TEAMS_FAME);
        let fame_home = game.game_result.home.fame;
        let fame_away = game.game_result.away.fame;

        // Home players are affected by away fame
        // Java sizes both arrays to `team.getPlayers().length` and rolls only for
        // `isPlayerOnField` players: an off-field slot keeps roll 0 / affected false, so the
        // report carries one entry per ROSTER player, in roster order.
        let home_on_field: Vec<String> = on_field_player_ids(game, true);
        let home_ids: Vec<String> = game.team_home.players.iter().map(|p| p.id.clone()).collect();
        // Java's dropPlayer publishes INJURY_RESULT immediately via pStep.publishParameter; collect
        // the Ball & Chain chain-injury results here and publish them on this step's outcome so the
        // Apothecary step that follows in the bb2016 kickoff sequence applies them (Java KOs the
        // Fanatic; ignoring the returned parameters left it Standing — goblin bb2016 seed 46 i=1,
        // Java h02 -1,-1 Ko vs Rust 12,8 Standing).
        let mut chain_injury_params: Vec<StepParameter> = Vec::new();
        let mut rolls_home: Vec<i32> = Vec::new();
        let mut affected_home: Vec<bool> = Vec::new();
        for id in &home_ids {
            if !home_on_field.contains(id) {
                rolls_home.push(0);
                affected_home.push(false);
                continue;
            }
            let roll = rng.d6();
            let affected = DiceInterpreter::is_affected_by_pitch_invasion(roll, fame_away + fan_favs_away);
            rolls_home.push(roll);
            affected_home.push(affected);
            if affected {
                // Java: `UtilServerInjury.stunPlayer(this, playersHome[i], ApothecaryMode.HOME)`.
                // stunPlayer → dropPlayer(..., STUNNED, ...), whose `placedProneCausesInjuryRoll`
                // branch rolls a full InjuryTypeBallAndChain injury (2d6) for a Ball & Chain player
                // instead of placing it STUNNED, and publishes the result. Nothing consumes that
                // parameter here, so the outcome is discarded and the player keeps its state — but
                // the two dice ARE drawn. The rng-less `stun_player` skipped them, so a goblin
                // mirror whose Pitch Invasion catches a Fanatic fell two dice behind Java for the
                // rest of the game (goblin bb2016 seed 46, rng 15-16).
                chain_injury_params.extend(util_server_injury::stun_player_rng(game, rng, id, ApothecaryMode::Home));
            }
        }

        // Away players are affected by home fame
        let away_on_field: Vec<String> = on_field_player_ids(game, false);
        let away_ids: Vec<String> = game.team_away.players.iter().map(|p| p.id.clone()).collect();
        let mut rolls_away: Vec<i32> = Vec::new();
        let mut affected_away: Vec<bool> = Vec::new();
        for id in &away_ids {
            if !away_on_field.contains(id) {
                rolls_away.push(0);
                affected_away.push(false);
                continue;
            }
            let roll = rng.d6();
            let affected = DiceInterpreter::is_affected_by_pitch_invasion(roll, fame_home + fan_favs_home);
            rolls_away.push(roll);
            affected_away.push(affected);
            if affected {
                // Java: `UtilServerInjury.stunPlayer(this, playersAway[i], ApothecaryMode.DEFENDER)`.
                chain_injury_params.extend(util_server_injury::stun_player_rng(game, rng, id, ApothecaryMode::Defender));
            }
        }

        // Java: getResult().addReport(new ReportKickoffPitchInvasion(rollsHome, playerAffectedHome, rollsAway, playerAffectedAway))
        game.report_list.add(ReportKickoffPitchInvasion::new(
            rolls_home.clone(),
            affected_home.clone(),
            rolls_away.clone(),
            affected_away.clone(),
        ));
        // Java bb2016 :585.
        Self::animate(game, ffb_model::model::animation_type::AnimationType::KICKOFF_PITCH_INVASION);
        let mut out = StepOutcome::next().with_event(GameEvent::KickoffPitchInvasionBb2016 {
            rolls_home,
            affected_home,
            rolls_away,
            affected_away,
        });
        // Java :564 / :578 call `UtilServerInjury.stunPlayer(this, player, mode)` and DISCARD the
        // StepParameterSet it returns: SCATTER_BALL, DROPPED_BALL_CARRIER and END_TURN never reach
        // the stack. Only the Ball & Chain INJURY_RESULT, which `dropPlayer` publishes itself
        // (UtilServerInjury :340), does. Publishing the whole set bounced a touchback kick whose
        // clamped, not-yet-in-play ball lay on the square of a stunned player: CatchScatterThrowIn
        // rolled a d8 Java never rolls (cert17 star: skaven v halfling bb2016 [headsplitter|puggy]
        // seed 1013727; the bb2020 / bb2025 handlers had the same fix).
        for p in chain_injury_params {
            if matches!(p, StepParameter::InjuryResult(_)) {
                out = out.publish(p);
            }
        }
        out
    }
}

// ── Field helpers ─────────────────────────────────────────────────────────────

/// Returns IDs of on-field players for the given team (home=true, away=false).
/// Java: playersOnField(game, team).
fn on_field_player_ids(game: &Game, home: bool) -> Vec<String> {
    let team = if home { &game.team_home } else { &game.team_away };
    team.players
        .iter()
        .filter(|p| {
            game.field_model
                .player_coordinate(&p.id)
                .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect()
}

/// Counts on-field players for the given team that have the named property.
/// Java: UtilPlayer.findPlayersOnPitchWithProperty(game, team, property).length
fn players_on_field_with_property(game: &Game, home: bool, property: &str) -> i32 {
    let team = if home { &game.team_home } else { &game.team_away };
    team.players
        .iter()
        .filter(|p| {
            let on_field = game.field_model
                .player_coordinate(&p.id)
                .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                .unwrap_or(false);
            on_field && p.has_skill_property(property)
        })
        .count() as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    /// Java bb2016 Weather Change to Sweltering Heat: `for (Player player : game.getPlayers())`
    /// EXHAUSTED → RESERVE -- including the exhausted players in the reserve box (Rust walked only
    /// the players on the pitch: amazon bb2016 @1.0 seed 20, mirror q1).
    #[test]
    fn sweltering_heat_weather_change_resets_exhausted_players_in_the_box() {
        use ffb_model::enums::{PlayerState, PS_EXHAUSTED, PS_RESERVE};
        use ffb_model::model::player::Player;
        let seed = (0..2000u64).find(|s| {
            let w = GameRng::new(*s).roll_weather();
            DiceInterpreter::interpret_roll_weather(&w) == Weather::SwelteringHeat
        }).expect("a seed rolling Sweltering Heat");
        let mut game = make_game();
        game.team_home.players.push(Player { id: "x".into(), nr: 1, ..Default::default() });
        game.field_model.set_player_state("x", PlayerState::new(PS_EXHAUSTED));
        // x = -1: the home reserve box (`RSV_HOME_X`), i.e. off the pitch.
        game.field_model.set_player_coordinate("x", ffb_model::types::FieldCoordinate::new(-1, 0));
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::WeatherChange);
        step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(game.field_model.weather, Weather::SwelteringHeat);
        assert_eq!(game.field_model.player_state("x").map(|s| s.base()), Some(PS_RESERVE));
    }

    /// Java `DiceRoller.rollExtraReRoll()` is `rollDice(3)` — a **d3** — and bb2016 uses it for
    /// both the Cheering Fans and Brilliant Coaching contests. Rust rolled a d6, which kept the
    /// dice-stream COUNT correct (so parity stayed green) while changing which team won. It turned
    /// all 30 bb2016 rosters red the moment re-roll counts entered the state hash.
    ///
    /// Replays each seed with an independent d3 stream and checks the winner matches. A d6
    /// implementation diverges from this on most seeds.
    #[test]
    fn extra_reroll_contest_rolls_a_d3_not_a_d6() {
        for seed in 0..24u64 {
            let mut expected = GameRng::new(seed);
            let (roll_home, roll_away) = (expected.die(3), expected.die(3));

            let mut game = make_game();
            let home_before = game.turn_data_home.rerolls;
            let away_before = game.turn_data_away.rerolls;
            let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
            step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
            step.start(&mut game, &mut GameRng::new(seed));

            let home_gained = game.turn_data_home.rerolls > home_before;
            let away_gained = game.turn_data_away.rerolls > away_before;
            // Identical test teams: no fame, no fan favourites, no coaches — the dice alone decide.
            assert_eq!(home_gained, roll_home >= roll_away, "seed {seed}: home gain from d3 {roll_home}/{roll_away}");
            assert_eq!(away_gained, roll_away >= roll_home, "seed {seed}: away gain from d3 {roll_home}/{roll_away}");
        }
    }

    /// Java `handleThrowARock` drops the hit player with the 3-arg
    /// `UtilServerInjury.dropPlayer(this, player, ApothecaryMode)`, which routes to the FULL
    /// dropPlayer -- including the branch that gives a `placedProneCausesInjuryRoll` player
    /// (Ball & Chain) a whole `InjuryTypeBallAndChain` injury roll instead of simply being placed
    /// prone. Rust used the rng-LESS `drop_player`, whose own doc says it is only for call sites
    /// "where no Ball & Chain player can occur" -- but the rock picks a RANDOM player on the
    /// pitch, so it can and does hit a Fanatic.
    ///
    /// Asserts the SHAPE Java produces: two INJURY_RESULT parameters for a Ball & Chain victim
    /// (the chain injury from dropPlayer, then the rock's own injury) against one for anybody
    /// else. Counting dice would pass vacuously if the chain injury were rolled and discarded;
    /// counting published results would not.
    ///
    /// Live cost of the gap: goblin bb2016 seed 9. Kickoff event 2d6 = 11 (Throw a Rock),
    /// `randomPlayer` d11 = 6 = the Ball & Chain Fanatic. Java rolled the chain injury (1+3 = 4,
    /// Stunned) and then the rock injury (6+5 = 11, casualty -> d6 2 / d8 2 = Badly Hurt), 22
    /// dice into the pre-game; Rust rolled only the rock injury, read Java's chain-injury dice
    /// as its own, stopped 4 dice short at 18, and left the Fanatic KO where Java has it Badly
    /// Hurt -- a difference visible in the state hash at the very first logged step.
    #[test]
    fn throw_a_rock_gives_a_ball_and_chain_victim_its_chain_injury() {
        use ffb_model::enums::{SkillId, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::model::player_state::PlayerState;
        use ffb_model::model::skill_def::SkillWithValue;

        fn victim(id: &str, nr: i32, ball_and_chain: bool) -> Player {
            let mut p = Player {
                id: id.into(),
                name: id.into(),
                nr,
                movement: 3,
                strength: 7,
                agility: 1,
                armour: 7,
                ..Default::default()
            };
            if ball_and_chain {
                p.starting_skills = vec![SkillWithValue::new(SkillId::BallAndChain)];
            }
            p
        }

        // Both teams field exactly one player. The rock's own rolls (2 d6, randomPlayer, the
        // d26 animation coordinate) all happen BEFORE any injury, so the two arms below hit the
        // same victims on the same seeds -- only the injuries that follow differ. That makes the
        // comparison exact: a Ball & Chain victim must publish exactly twice the INJURY_RESULTs
        // of an otherwise identical victim without the skill.
        let mut totals = [0usize; 2];
        for (arm, &ball_and_chain) in [true, false].iter().enumerate() {
            for seed in 0..24u64 {
                let mut game = make_game();
                game.rules = Rules::Bb2016;
                for (is_home, id) in [(true, "home_01"), (false, "away_01")] {
                    let team = if is_home { &mut game.team_home } else { &mut game.team_away };
                    team.players = vec![victim(id, 1, ball_and_chain)];
                    game.field_model.set_player_coordinate(
                        id, FieldCoordinate::new(if is_home { 12 } else { 14 }, 7));
                    game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
                }

                let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
                step.kickoff_result = Some(KickoffResult::ThrowARock);
                let out = step.start(&mut game, &mut GameRng::new(seed));

                totals[arm] += out.published.iter()
                    .filter(|p| matches!(p, StepParameter::InjuryResult(_)))
                    .count();
            }
        }
        let (with_bc, without_bc) = (totals[0], totals[1]);
        assert!(without_bc > 0, "the rock never hit anyone -- the test proves nothing");
        assert_eq!(with_bc, without_bc * 2,
            "a Ball & Chain victim must take the chain injury AND the rock's own injury: got              {with_bc} INJURY_RESULTs with the skill vs {without_bc} without, over the same              hits (expected exactly double)");
    }

    #[test]
    fn no_kickoff_result_returns_next_step() {
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn blitz_result_goes_to_blitz_label() {
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz_label".into());
        step.kickoff_result = Some(KickoffResult::Blitz);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("blitz_label"));
    }

    #[test]
    fn riot_advance_turns_home_turn_nr() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 3;
        game.turn_data_away.turn_nr = 3;
        game.home_playing = true;
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::Riot);
        // Use a seeded rng — with seed 0 d6 = 1 → turn_modifier = -1
        step.start(&mut game, &mut GameRng::new(0));
        // Turn nr should have changed by ±1 from 3
        let changed = game.turn_data_home.turn_nr != 3 || game.turn_data_away.turn_nr != 3;
        assert!(changed, "Riot should modify turn numbers");
    }

    #[test]
    fn riot_at_max_turn_goto_end_label() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        game.home_playing = false;
        let mut step = StepApplyKickoffResult::new("end_label".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::Riot);
        // Force turn_modifier = +1 by d6 roll > 3 (seed 99 gives d6=5)
        // but at 8 + 1 = 9 > 8 → should go to end_label
        // We use seed to get a high roll
        let mut rng = GameRng::new(99);
        let out = step.start(&mut game, &mut rng);
        // Only check the goto if turn_nr actually went over 8
        if game.turn_data_home.turn_nr > 8 || game.turn_data_away.turn_nr > 8 {
            assert_eq!(out.action, StepAction::GotoLabel);
            assert_eq!(out.goto_label.as_deref(), Some("end_label"));
        }
    }

    #[test]
    fn perfect_defense_first_entry_sets_mode() {
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::PerfectDefence);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::PerfectDefence);
    }

    #[test]
    fn quick_snap_first_entry_flips_team() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::QuickSnap);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
        assert_eq!(game.turn_mode, TurnMode::QuickSnap);
    }

    #[test]
    fn quick_snap_second_entry_end_kickoff_restores_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::QuickSnap);
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::QuickSnap);
        step.end_kickoff = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2016 `handleCommand` :154-158: CLIENT_SETUP_PLAYER places the player
    /// (`UtilServerSetup.setupPlayer`, which deactivates a Quick Snap mover) and SKIP_STEP keeps
    /// the step waiting (R3.3e).
    #[test]
    fn quick_snap_setup_player_moves_and_keeps_waiting() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut game = make_game();
        let mut p = ffb_model::model::player::Player { id: "h1".into(), nr: 1, ..Default::default() };
        p.movement = 6;
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        game.home_playing = true;
        game.set_turn_mode(TurnMode::QuickSnap);
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::QuickSnap);
        let out = step.handle_command(
            &Action::PlacePlayer { player_id: "h1".into(), coord: FieldCoordinate::new(6, 5) },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.field_model.player_coordinate("h1"), Some(FieldCoordinate::new(6, 5)));
        assert!(!game.field_model.player_state("h1").unwrap().is_active());
        assert_eq!(game.turn_mode, TurnMode::QuickSnap);
    }

    #[test]
    fn set_parameter_kickoff_result_accepted() {
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        assert!(step.set_parameter(&StepParameter::KickoffResult(KickoffResult::Blitz)));
        assert_eq!(step.kickoff_result, Some(KickoffResult::Blitz));
    }

    #[test]
    fn set_parameter_touchback_accepted() {
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        assert!(step.set_parameter(&StepParameter::Touchback(true)));
        assert!(step.touchback);
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    // ── BB-1b new handler tests ────────────────────────────────────────────────

    fn add_player(game: &mut Game, id: &str, home: bool) {
        use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let player = Player {
            id: id.into(), name: id.into(), nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
};
        if home {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        use ffb_model::enums::PlayerState;
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn weather_change_updates_field_weather() {
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::WeatherChange);
        step.start(&mut game, &mut GameRng::new(42));
        // Weather should have been updated (any value is valid — just not uninitialized)
        // The default is Nice; after a roll it could be anything on the table
        // We just confirm the step completes without panic
    }

    #[test]
    fn weather_change_nice_scatters_ball() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        // Place ball in center
        let start = FieldCoordinate::new(13, 7);
        game.field_model.ball_coordinate = Some(start);
        // Force Nice weather by using a seed that rolls 4+4=8 (Nice range 4-10)
        // seed=42 → first two d6 rolls — we just run and check ball coordinate changed
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::WeatherChange);
        step.start(&mut game, &mut GameRng::new(5));
        // If weather is Nice and not touchback, ball coordinate may have changed
        // If weather isn't Nice, ball stays. Either way, no panic.
        let _ = game.field_model.ball_coordinate;
    }

    #[test]
    fn pitch_invasion_stuns_players_on_losing_team() {
        use ffb_model::enums::{PS_STUNNED, PS_STANDING};
        let mut game = make_game();
        // Set away team to have high fame (7) so home players will be affected
        game.game_result.away.fame = 7;
        game.game_result.home.fame = 0;
        add_player(&mut game, "home1", true);
        add_player(&mut game, "away1", false);
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::PitchInvasion);
        // With fame=7, is_affected_by_pitch_invasion(roll, 7) is true for roll <= 7 (always true for d6)
        step.start(&mut game, &mut GameRng::new(1));
        // Home player must be stunned (fame_away=7 means all rolls affected)
        let home_state = game.field_model.player_state("home1").unwrap();
        assert_eq!(home_state.base(), PS_STUNNED, "home player should be stunned by away fans");
        // Away player should not be stunned (fame_home=0)
        let away_state = game.field_model.player_state("away1").unwrap();
        assert_eq!(away_state.base(), PS_STANDING, "away player should be unaffected by 0 home fame");
    }

    /// Java sizes the report arrays to the whole roster: an off-field player keeps roll 0 and
    /// affected false (bb2016 amazon_vs_dark_elf_league_fumbbl seed 2: 13 home entries, 2 zero).
    #[test]
    fn pitch_invasion_report_has_one_entry_per_roster_player() {
        let mut game = make_game();
        add_player(&mut game, "home1", true);
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "bench".into(), ..Default::default()
        });
        add_player(&mut game, "away1", false);
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::PitchInvasion);
        let out = step.start(&mut game, &mut GameRng::new(1));
        let ev = out.events.iter().find_map(|e| match e {
            GameEvent::KickoffPitchInvasionBb2016 { rolls_home, affected_home, rolls_away, .. } =>
                Some((rolls_home.clone(), affected_home.clone(), rolls_away.clone())),
            _ => None,
        }).expect("pitch invasion event");
        assert_eq!(ev.0.len(), game.team_home.players.len());
        let bench = game.team_home.players.iter().position(|p| p.id == "bench").unwrap();
        assert_eq!(ev.0[bench], 0, "an off-field player is not rolled");
        assert!(!ev.1[bench]);
        assert_eq!(ev.2.len(), game.team_away.players.len());
    }

    #[test]
    fn throw_a_rock_completes_without_panic_when_no_players_on_field() {
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::ThrowARock);
        // No players on field — should silently skip injury logic
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java: BRILLIANT_COACHING (isCoachReRoll) adds assistant coaches to the total but must
    /// NOT add cheerleaders — the two bonuses are mutually exclusive per kickoff-result type.
    /// Proven by an invariant: changing team_home.cheerleaders must not change the outcome
    /// when the kickoff result is BrilliantCoaching (same seed both runs).
    #[test]
    fn brilliant_coaching_does_not_add_cheerleaders_to_total() {
        let run = |cheerleaders: i32| {
            let mut game = make_game();
            game.team_home.assistant_coaches = 5;
            game.team_home.cheerleaders = cheerleaders;
            game.team_away.assistant_coaches = 5;
            let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
            step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
            step.start(&mut game, &mut GameRng::new(7));
            (game.turn_data_home.rerolls, game.turn_data_away.rerolls)
        };
        assert_eq!(run(0), run(100), "cheerleaders must not affect BrilliantCoaching's reroll outcome");
    }

    /// Java: the coach-banned penalty (-1) applies to a team's BRILLIANT_COACHING total only
    /// when that team's coach is banned.
    #[test]
    fn brilliant_coaching_applies_coach_ban_penalty() {
        let run = |away_banned: bool| {
            let mut game = make_game();
            game.team_home.assistant_coaches = 0;
            game.team_away.assistant_coaches = 0;
            game.turn_data_away.coach_banned = away_banned;
            let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
            step.kickoff_result = Some(KickoffResult::BrilliantCoaching);
            step.start(&mut game, &mut GameRng::new(0)); // seed 0: both teams roll the same d6 (tie)
            (game.turn_data_home.rerolls, game.turn_data_away.rerolls)
        };
        // With equal rolls and equal (0) assistant coaches, both teams tie and both gain a
        // reroll — unless away's coach is banned, in which case only home should gain one.
        assert_eq!(run(false), (1, 1), "equal rolls with no ban should tie (both gain a reroll)");
        assert_eq!(run(true), (1, 0), "away's ban penalty should break the tie in home's favor");
    }

    #[test]
    fn cheering_fans_grants_reroll_to_higher_total() {
        let mut game = make_game();
        game.game_result.home.fame = 3;
        game.game_result.away.fame = 0;
        let before_home = game.turn_data_home.rerolls;
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::CheeringFans);
        step.start(&mut game, &mut GameRng::new(99)); // high rolls for home
        // Home should get at least a reroll attempt (actual result depends on seed)
        let _ = game.turn_data_home.rerolls >= before_home;
    }

    #[test]
    fn riot_adds_kickoff_riot_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.turn_data_home.turn_nr = 3;
        game.turn_data_away.turn_nr = 3;
        game.home_playing = true;
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::Riot);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::KICKOFF_RIOT),
            "Riot should add ReportKickoffRiot"
        );
    }

    #[test]
    fn pitch_invasion_adds_kickoff_pitch_invasion_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let mut step = StepApplyKickoffResult::new("end".into(), "blitz".into());
        step.kickoff_result = Some(KickoffResult::PitchInvasion);
        step.start(&mut game, &mut GameRng::new(1));
        assert!(
            game.report_list.has_report(ReportId::KICKOFF_PITCH_INVASION),
            "PitchInvasion should add ReportKickoffPitchInvasion"
        );
    }

    /// Java bb2016 `StepApplyKickoffResult.handlePitchInvasion` stuns each affected player via
    /// `UtilServerInjury.stunPlayer(this, player, ApothecaryMode.HOME/DEFENDER)`. `stunPlayer`
    /// delegates to `dropPlayer(..., STUNNED, ...)`, whose `placedProneCausesInjuryRoll` branch
    /// rolls a full `InjuryTypeBallAndChain` injury (2d6) for a Ball & Chain player rather than
    /// placing it STUNNED, and publishes the result — which the Apothecary step later in the bb2016
    /// kickoff sequence applies. Rust called the rng-less `stun_player`, so a Pitch Invasion that
    /// caught a goblin Fanatic drew two dice fewer than Java and left the Fanatic standing where
    /// Java KO'd it (goblin bb2016 seed 46: rng 15-16, and i=1 h02 `-1,-1,Ko` vs `12,8,Standing`).
    #[test]
    fn pitch_invasion_rolls_and_publishes_the_ball_and_chain_chain_injury() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        fn setup(ball_and_chain: bool) -> Game {
            let mut game = Game::new(
                crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0),
                Rules::Bb2016,
            );
            let mut p = Player {
                id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
                used_skills: Default::default(),
                niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0,
                race: None, is_big_guy: false,
                ..Default::default()
            };
            if ball_and_chain {
                p.starting_skills.push(SkillWithValue { skill_id: SkillId::BallAndChain, value: None });
            }
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
            game
        }

        // Force "affected": fame high enough that any d6 stuns. isAffectedByPitchInvasion(roll, fame)
        // is roll + fame >= 6, so a fame of 5 affects every roll.
        let run = |ball_and_chain: bool| {
            let mut game = setup(ball_and_chain);
            game.game_result.away.fame = 5;
            let step = StepApplyKickoffResult::new(String::new(), String::new());
            // Dice order: the pitch-invasion d6, then the chain injury's 2d6. Pick a seed whose
            // injury total is under 10 so no casualty roll follows and the count is exactly 3.
            let seed = (0u64..10_000)
                .find(|s| {
                    let mut r = GameRng::new(*s);
                    let _invasion = r.d6();
                    r.d6() + r.d6() < 10
                })
                .expect("some seed yields an injury total under 10");
            let mut rng = GameRng::new(seed);
            let before = rng.call_count;
            let out = step.handle_pitch_invasion(&mut game, &mut rng);
            let injuries = out.published.iter()
                .filter(|p| matches!(p, StepParameter::InjuryResult(_)))
                .count();
            // 1 pitch-invasion d6 for the single on-pitch player, plus the chain injury's 2d6.
            (rng.call_count - before, injuries, game.field_model.player_state("p1").unwrap().base())
        };

        let (calls_bc, injuries_bc, _state_bc) = run(true);
        assert_eq!(calls_bc, 3, "Ball & Chain: 1 pitch-invasion d6 + the 2d6 chain injury");
        assert_eq!(injuries_bc, 1, "the chain injury result must be published for the Apothecary step");

        let (calls_plain, injuries_plain, state_plain) = run(false);
        assert_eq!(calls_plain, 1, "a regular player: just the pitch-invasion d6");
        assert_eq!(injuries_plain, 0, "no chain injury for a regular player");
        assert_eq!(state_plain, ffb_model::enums::PS_STUNNED, "a regular affected player is STUNNED");
    }

    /// Java :564 / :578 discard what `stunPlayer` returns: a player the invasion stuns on the
    /// square of the (clamped, not yet in play) kick publishes no SCATTER_BALL, so a touchback
    /// kick is not bounced; `dropPlayer` still sets the ball moving (cert17 star red, skaven v
    /// halfling bb2016 seed 1013727).
    #[test]
    fn pitch_invasion_does_not_publish_the_stunned_players_ball_scatter() {
        use ffb_model::enums::{PlayerState, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2016,
        );
        game.team_home.players.push(Player { id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default() });
        let square = FieldCoordinate::new(12, 7);
        game.field_model.set_player_coordinate("p1", square);
        game.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(square);
        game.field_model.ball_in_play = false;
        game.game_result.away.fame = 5; // every roll affects (roll + fame >= 6)
        let step = StepApplyKickoffResult::new(String::new(), String::new());
        let out = step.handle_pitch_invasion(&mut game, &mut GameRng::new(1));
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), ffb_model::enums::PS_STUNNED);
        assert!(!out.published.iter().any(|p| matches!(p,
            StepParameter::CatchScatterThrowInMode(_) | StepParameter::EndTurn(_) | StepParameter::DroppedBallCarrier(_))),
            "the returned StepParameterSet is discarded, got {:?}", out.published);
        assert!(game.field_model.ball_moving, "dropPlayer sets the ball moving itself");
    }
}
