use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::enums::ReRollSource;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{CatchScatterThrowInMode, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, find_player_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use ffb_mechanics::modifiers::pickup_modifier_factory::PickupModifierFactory;
use ffb_mechanics::modifiers::pickup_context::PickupContext;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.move.StepPickUp.
///
/// Agility roll to pick up the ball.  Skips if `ignore` or ball not at player's square.
/// On success → NEXT_STEP (+ END_PLAYER_ACTION if SecureTheBall).
/// On failure → CATCH_SCATTER_THROW_IN_MODE(FailedPickUp) + END_TURN + GOTO failure label.
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory), THROWN_PLAYER_ID (optional).
/// Sets: CATCH_SCATTER_THROW_IN_MODE, FEEDING_ALLOWED, END_TURN, END_PLAYER_ACTION.
///
/// Re-roll order (mirroring Java AbstractStepWithReRoll):
///   1. Skill re-roll (e.g. Sure Hands — property canRerollPickup) — auto-used (unless secureTheBall)
///   2. Team Re-Roll token (TRR) — offered via ReRollOffer prompt
///
/// secureTheBall: set from PlayerAction::SecureTheBall — uses agility 2 for minimum roll, skips skill reroll, publishes EndPlayerAction(true) on success.
/// CLIENT_PICK_UP_CHOICE (Trickster optional path, the dialog is StepTrickster's) sets attemptPickUp.
pub struct StepPickUp {
    /// Java: fGotoLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: thrownPlayerId (init param — for TTM sequences)
    pub thrown_player_id: Option<String>,
    /// Java: ignore — set via FollowupChoice(false), skip pick-up
    pub ignore: bool,
    /// Java: secureTheBall — action is PlayerAction::SECURE_THE_BALL
    pub secure_the_ball: bool,
    /// Java: optionalPickUp — Trickster path
    pub optional_pick_up: bool,
    /// Java: attemptPickUp — coach answer to optional pick-up dialog
    pub attempt_pick_up: bool,
    /// Java: overridePlayerId — alternative picker (e.g. Raiding Party)
    pub override_player_id: Option<String>,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// Persisted roll for re-roll (Java rolls inside pickUp() on first call)
    roll: i32,
}

impl StepPickUp {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            thrown_player_id: None,
            ignore: false,
            secure_the_ball: false,
            optional_pick_up: false,
            attempt_pick_up: false,
            override_player_id: None,
            re_roll_state: ReRollState::new(),
            roll: 0,
        }
    }
}

impl Step for StepPickUp {
    fn id(&self) -> StepId { StepId::PickUp }

    /// Java `toJsonValue` (:273-283) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_FAILURE,
    /// THROWN_PLAYER_ID, IGNORE, SECURE_THE_BALL_USED, PICK_UP_OPTIONAL, ATTEMPT_PICK_UP,
    /// PLAYER_ON_BALL_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("ignore".into(), self.ignore.into());
        obj.insert("secureTheBallUsed".into(), self.secure_the_ball.into());
        obj.insert("pickUpOptional".into(), self.optional_pick_up.into());
        obj.insert("attemptPickup".into(), self.attempt_pick_up.into());
        obj.insert("playerOnBallId".into(), self.override_player_id.as_deref().into());
    }

    /// Java `bb2025.move.StepPickUp.initFrom`: AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE, THROWN_PLAYER_ID, IGNORE, SECURE_THE_BALL_USED, PICK_UP_OPTIONAL,
    /// ATTEMPT_PICKUP, PLAYER_ON_BALL_ID.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.ignore = j.bool("ignore");
        self.secure_the_ball = j.bool("secureTheBallUsed");
        self.optional_pick_up = j.bool("pickUpOptional");
        self.attempt_pick_up = j.bool("attemptPickup");
        self.override_player_id = j.opt_str("playerOnBallId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                // Agent declined — clear source so execute_step sees None → fail
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            // Java :128-131: CLIENT_PICK_UP_CHOICE sets attemptPickUp, then EXECUTE_STEP.
            Action::PickUpChoice { pick_up } => {
                self.attempt_pick_up = *pick_up;
                self.execute_step(game, rng)
            }
            // UseReRoll { true } and any other command → execute
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            // n18 (0b530bc1d, 04-02; StepPickUp.java:97-99 at 0909): SKIP sets ignore. Only the
            // bb2025 TentaclesBehaviour publishes it to a move sequence, from TENTACLES_HOLD_SKIPS_PICK_UP
            // on (3.2.0 has no SKIP case; nothing publishes it there at the base revision).
            StepParameter::Skip(v) => { self.ignore = *v; true }
            StepParameter::FollowupChoice(v) => { self.ignore = !v; true }
            StepParameter::PickUpOptional(v) => { self.optional_pick_up = *v; self.ignore = false; true }
            StepParameter::PlayerOnBallId(v) => { self.override_player_id = Some(v.clone()); true }
            StepParameter::AttemptPickUp(v) => { self.attempt_pick_up = *v; self.ignore = false; true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepPickUp {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: secureTheBall = actingPlayer.getPlayerAction() == PlayerAction.SECURE_THE_BALL
        self.secure_the_ball = game.acting_player.player_action == Some(PlayerAction::SecureTheBall);

        if self.optional_pick_up && !self.attempt_pick_up {
            return StepOutcome::next();
        }
        if self.ignore {
            return StepOutcome::next();
        }

        let player_id = self.override_player_id.clone()
            .or_else(|| self.thrown_player_id.clone())
            .or_else(|| game.acting_player.player_id.clone());

        let is_pick_up = {
            let coord = player_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id));
            game.field_model.ball_in_play
                && game.field_model.ball_moving
                && coord.is_some()
                && coord == game.field_model.ball_coordinate
        };
        if !is_pick_up {
            return StepOutcome::next();
        }

        let has_tacklezones = player_id.as_deref()
            .and_then(|id| game.field_model.player_state(id))
            .map(|s| s.has_tacklezones())
            .unwrap_or(true);
        if !has_tacklezones {
            let label = self.goto_label_on_failure.clone();
            let acting_team_has_player = player_id.as_deref()
                .map(|id| game.active_team().has_player(id))
                .unwrap_or(false);
            let has_prevent = player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::PREVENT_PICKUP))
                .unwrap_or(false);
            let mut out = StepOutcome::goto(&label)
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp));
            if acting_team_has_player && !has_prevent {
                out = out.publish(StepParameter::EndTurn(true));
            }
            return out;
        }

        // Java: if (ReRolledActions.PICK_UP == getReRolledAction()) { try useReRoll or fail }
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "PICKUP").unwrap_or(false);
        if already_rerolled {
            let pid = player_id.as_deref().unwrap_or("").to_owned();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &pid, rng))
                .unwrap_or(false);
            if !consumed {
                // Java: this doPickUp=false branch only gates on optionalPickUp,
                // unlike the pickUp() FAILURE case which also checks preventPickup.
                return self.fail_pick_up(game, &player_id, false);
            }
            // Roll was reset to 0 when the re-roll offer was issued; a fresh d6 is rolled below
        }

        self.pick_up(game, rng, player_id)
    }

    fn pick_up(&mut self, game: &mut Game, rng: &mut GameRng, player_id: Option<String>) -> StepOutcome {
        // Java: pickUp(player) checks prevent skills first, before rolling, and treats
        // it as an ordinary FAILURE (same optionalPickUp/preventPickup gated outcome).
        let prevent = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| {
                p.has_skill_property(NamedProperties::PREVENT_HOLD_BALL)
                    || p.has_skill_property(NamedProperties::PREVENT_PICKUP)
            })
            .unwrap_or(false);
        if prevent {
            return self.fail_pick_up(game, &player_id, true);
        }

        if self.roll == 0 {
            self.roll = rng.d6();
        }

        let factory = PickupModifierFactory::for_rules(game.rules);
        let (minimum_roll, mod_names): (i32, Vec<String>) = if let Some(pid) = player_id.as_deref() {
            if let Some(player) = game.player(pid) {
                let ctx = PickupContext::new(game, player);
                let mods = factory.find_applicable(&ctx);
                let skill_mods = factory.find_skill_modifiers(&ctx);
                let all: Vec<&ffb_mechanics::modifiers::pickup_modifier::PickupModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
                // Java: secureTheBall uses fixed agility 2; otherwise player agility
                let effective_agility = if self.secure_the_ball { 2 } else { player.agility as i32 };
                let min = PickupModifierFactory::minimum_roll(effective_agility, &all);
                // Java `ReportSkillRoll.toJsonValue` writes each modifier by NAME (the stream shows "Big Hand",
                // not its report string) -- cross sweep 3 oracle check: "Big Hand" java=2 rust=0.
                let names: Vec<String> = all.iter().map(|m| m.get_name().to_string()).collect();
                (min, names)
            } else {
                (2, vec![])
            }
        } else {
            (2, vec![])
        };

        let successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);
        if std::env::var_os("FFB_TRACE").is_some() {
            let pid = player_id.as_deref().unwrap_or("-");
            let coord = game.field_model.player_coordinate(pid);
            let tz = ffb_model::util::util_player::UtilPlayer::find_tacklezones(game, pid);
            eprintln!("RPICKUP pid={pid} roll={} min={} coord={:?} tz={} mods={:?}",
                self.roll, minimum_roll, coord, tz, mod_names);
        }

        // Java line 191: addReport(new ReportPickupRoll(...)). BB2025's `StepPickUp` builds the
        // bb2025 report, which carries `secureTheBallUsed`; the bb2020 edition of the same step
        // builds the mixed one without it. Rust served both editions the mixed report (report
        // diff, H.50).
        {
            let re_rolled = self.re_roll_state.re_rolled_action.as_ref()
                .map(|a| a.name == "PICKUP").unwrap_or(false)
                && self.re_roll_state.re_roll_source.is_some();
            use ffb_model::report::bb2025::report_pickup_roll::ReportPickupRoll;
            game.report_list.add(ReportPickupRoll::new(
                player_id.clone(),
                successful,
                self.roll,
                minimum_roll,
                re_rolled,
                mod_names,
                self.secure_the_ball,
            ));
        }

        // Emit one GameEvent per resolved roll (monolith parity: initial roll and
        // re-rolled resolution each produce their own PickupRoll event).
        let re_rolled = self.re_roll_state.re_rolled_action.as_ref()
            .map(|a| a.name == "PICKUP").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();
        let roll_event = ffb_model::events::GameEvent::PickupRoll {
            player_id: player_id.clone().unwrap_or_default(),
            target: minimum_roll,
            roll: self.roll,
            success: successful,
            rerolled: re_rolled,
        };

        if successful {
            game.field_model.ball_moving = false;
            game.step_sound = Some(ffb_model::model::SoundId::PICKUP);
            // Coverage: `GameEvent::BallPickedUp` had no construction site anywhere in the engine,
            // so a successful pick-up reported the ROLL but never the ball changing hands — 4,362
            // pickup rolls per 8,700 games, and `ball_picked_up` read 0. Report-only.
            let picked_up = ffb_model::events::GameEvent::BallPickedUp {
                player_id: player_id.clone().unwrap_or_default(),
                coord: game.field_model.ball_coordinate.unwrap_or(ffb_model::types::FieldCoordinate::new(-1, -1)),
            };
            let mut out = StepOutcome::next().with_event(roll_event).with_event(picked_up);
            if self.secure_the_ball {
                out = out.publish(StepParameter::EndPlayerAction(true));
            }
            return out;
        }

        // Failure path — attempt re-roll if first failure
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "PICKUP").unwrap_or(false);

        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("PICKUP"));

            // Skill re-roll (Java: UtilCards.getRerollSource) — skip if secureTheBall
            if !self.secure_the_ball {
                // Java :250 `UtilCards.getRerollSource(player, PICK_UP)`: the PICK-UP player, not
                // the acting one (a Raiding Party team-mate moved onto the ball keeps his Sure
                // Hands; bb2020 twin found on gnome v dwarf seed 1055111).
                let skill_source = player_id.as_deref()
                    .and_then(|id| game.player(id))
                    .and_then(|p| find_player_reroll_source(p, "PICKUP"));
                if let Some(source) = skill_source {
                    let pid = player_id.as_deref().unwrap_or("").to_owned();
                    use_reroll(game, &source, &pid, rng);
                    self.re_roll_state.re_roll_source = Some(source);
                    self.roll = 0;
                    // Failed initial roll resolved — event goes first, re-roll events follow.
                    let mut out = self.pick_up(game, rng, player_id);
                    out.events.insert(0, roll_event);
                    return out;
                }
            }

            // TRR offer. Java :256 calls the PLAYER overload
            // `askForReRollIfAvailable(gameState, player, PICK_UP, minimumRoll, false)`, which looks
            // no skill up by action: under Secure the Ball (which skips the skill re-roll, :251) the
            // acting-player overload found the thrower's Sure Hands and raised a bb2025 offer with no
            // team re-roll left (R3.4, human v orc bb2025 seed 1004056: two sampler draws Java never
            // spends).
            let pid = player_id.clone();
            if let Some(prompt) = ask_for_reroll_if_available_for(game, pid.as_deref(), "PICKUP", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                self.roll = 0; // reset so the re-roll gets a fresh d6
                return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
            }
        }

        self.fail_pick_up(game, &player_id, true).with_event(roll_event)
    }

    /// Java: shared logic behind the `case FAILURE:` branch in `executeStep()` (reached via
    /// `pickUp()`'s return value) and the `doPickUp = false` branch (reached when a re-roll
    /// was already used up and a further re-roll attempt fails/declines).
    ///
    /// Both branches gate GOTO_LABEL-vs-NEXT_STEP (and whether END_TURN is published) on
    /// `!optionalPickUp`; only the `case FAILURE` branch additionally requires
    /// `!player.hasSkillProperty(preventPickup)` — the `doPickUp = false` branch does not
    /// check preventPickup at all. `consider_prevent_pickup` selects which behavior applies.
    fn fail_pick_up(&self, game: &Game, player_id: &Option<String>, consider_prevent_pickup: bool) -> StepOutcome {
        let prevent_pickup = consider_prevent_pickup
            && player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::PREVENT_PICKUP))
                .unwrap_or(false);
        let go_to_failure_label = !self.optional_pick_up && !prevent_pickup;
        let label = self.goto_label_on_failure.clone();
        let mut out = if go_to_failure_label {
            StepOutcome::goto(&label)
        } else {
            StepOutcome::next()
        };
        out = out.publish(StepParameter::FeedingAllowed(false));
        if go_to_failure_label {
            out = out.publish(StepParameter::EndTurn(true));
        }
        out = out.publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::{SkillId, PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn add_player_at_ball(game: &mut Game, id: &str) {
        let coord = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        game.acting_player.player_id = Some(id.into());
    }

    fn add_player_at_ball_with_skill(game: &mut Game, id: &str, skill: SkillId) {
        let coord = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: skill, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        game.acting_player.player_id = Some(id.into());
    }

    #[test]
    fn ignore_returns_next_step() {
        let mut game = make_game();
        let mut step = StepPickUp::new("fail".into());
        step.ignore = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn optional_pick_up_declined_returns_next_step() {
        let mut game = make_game();
        let mut step = StepPickUp::new("fail".into());
        step.optional_pick_up = true;
        step.attempt_pick_up = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepPickUp:128-131: CLIENT_PICK_UP_CHOICE carries the coach's answer into
    /// attemptPickUp; a "pick up" answer on the optional path rolls the pick-up.
    #[test]
    fn pick_up_choice_command_sets_attempt_pick_up() {
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.optional_pick_up = true;
        let mut rng = GameRng::new(0);
        step.handle_command(&Action::PickUpChoice { pick_up: true }, &mut game, &mut rng);
        assert!(step.attempt_pick_up);
        assert!(rng.call_count >= 1, "the pick-up is rolled");
    }

    /// n18 (0b530bc1d): StepPickUp.java:97-99 at 0909, SKIP sets ignore.
    #[test]
    fn set_parameter_skip_sets_ignore() {
        let mut step = StepPickUp::new("fail".into());
        assert!(step.set_parameter(&StepParameter::Skip(true)));
        assert!(step.ignore);
    }

    #[test]
    fn set_parameter_followup_choice_false_sets_ignore() {
        let mut step = StepPickUp::new("fail".into());
        step.set_parameter(&StepParameter::FollowupChoice(false));
        assert!(step.ignore);
    }

    #[test]
    fn failure_without_reroll_goes_to_label() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1; // guaranteed fail (minimum >= 2)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn failure_publishes_end_turn_and_catch_mode() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp))));
    }

    #[test]
    fn optional_pick_up_failure_returns_next_step_not_goto_label() {
        // Java StepPickUp.executeStep() case FAILURE:
        //   if (!optionalPickUp && !player.hasSkillProperty(preventPickup)) {
        //       publish END_TURN(true); setNextAction(GOTO_LABEL, ...);
        //   } else {
        //       setNextAction(NEXT_STEP);
        //   }
        // When optionalPickUp is true, a failed roll (with no re-roll available) must
        // resolve to NEXT_STEP without ending the turn, not jump to the failure label.
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.optional_pick_up = true;
        step.attempt_pick_up = true;
        step.roll = 1; // guaranteed fail
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn success_sets_ball_not_moving() {
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 6; // guaranteed success
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.field_model.ball_moving);
    }

    #[test]
    fn failure_with_trr_offers_reroll_prompt() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    #[test]
    fn accept_reroll_then_success_returns_next_step() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        step.roll = 6; // success on re-roll
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_goes_to_failure_label() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn secure_the_ball_sets_flag_from_player_action() {
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 6;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(step.secure_the_ball, "secure_the_ball should be set from player action");
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn secure_the_ball_success_publishes_end_player_action() {
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 6; // guaranteed success
        let out = step.start(&mut game, &mut GameRng::new(0));
        let published: Vec<_> = out.published.iter()
            .filter(|p| matches!(p, StepParameter::EndPlayerAction(_)))
            .collect();
        assert!(!published.is_empty(), "secureTheBall success should publish EndPlayerAction");
        if let StepParameter::EndPlayerAction(v) = published[0] {
            assert!(v, "EndPlayerAction should be true");
        }
    }

    /// Java StepPickUp :251-260: under Secure the Ball the player's PICK_UP skill (Sure Hands) is
    /// not used, and the re-roll question goes through the PLAYER overload, which adds no
    /// action-keyed skill -- so with no team re-roll there is no dialog and the pick-up fails.
    /// 3.2.0 behaviour (from RE_ROLL_SKILL_ALWAYS_RESOLVED on, 0909 ReRollService.java:37-44
    /// resolves Sure Hands into the dialog).
    #[test]
    fn secure_the_ball_with_sure_hands_and_no_team_re_roll_asks_nothing() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_at_ball(&mut game, "p1");
        if let Some(p) = game.team_home.player_mut("p1") {
            p.extra_skills.push(ffb_model::model::skill_def::SkillWithValue::new(ffb_model::enums::SkillId::SureHands));
        }
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none(), "no re-roll offer, got {:?}", out.prompt);
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn secure_the_ball_not_set_without_secure_action() {
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        game.acting_player.player_action = Some(PlayerAction::Move);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 6;
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!step.secure_the_ball, "secure_the_ball should NOT be set for Move action");
    }

    #[test]
    fn success_emits_pickup_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 6;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PICK_UP_ROLL));
    }

    #[test]
    fn failure_emits_pickup_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_player_at_ball(&mut game, "p1");
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PICK_UP_ROLL));
    }
}
