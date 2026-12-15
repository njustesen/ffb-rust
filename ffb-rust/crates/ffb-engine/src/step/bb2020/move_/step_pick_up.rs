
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

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.move.StepPickUp.
///
/// Agility roll to pick up the ball.  Skips if `ignore` or ball not at player's square.
/// On success → NEXT_STEP.
/// On failure → FEEDING_ALLOWED(false), END_TURN (unless the player has preventPickup),
/// CATCH_SCATTER_THROW_IN_MODE(FailedPickUp), and ALWAYS GOTO the failure label.
///
/// Differs from the BB2025 class: no Secure the Ball, no optional pick-up (Trickster) with
/// its CLIENT_PICK_UP_CHOICE, no PLAYER_ON_BALL_ID override; and a failure always goes to the
/// failure label (bb2025 continues with NEXT_STEP for a preventPickup player).
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory), THROWN_PLAYER_ID (optional).
/// Sets: CATCH_SCATTER_THROW_IN_MODE, FEEDING_ALLOWED, END_TURN.
///
/// Re-roll order (mirroring Java AbstractStepWithReRoll):
///   1. Skill re-roll (e.g. Sure Hands — property canRerollPickup) — auto-used
///   2. Team Re-Roll token (TRR) — offered via ReRollOffer prompt
pub struct StepPickUp {
    /// Java: fGotoLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: thrownPlayerId (init param — for TTM sequences)
    pub thrown_player_id: Option<String>,
    /// Java: ignore — set via FollowupChoice(false), skip pick-up
    pub ignore: bool,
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
            re_roll_state: ReRollState::new(),
            roll: 0,
        }
    }
}

impl Step for StepPickUp {
    fn id(&self) -> StepId { StepId::PickUp }

    /// Java bb2020.move.StepPickUp `toJsonValue` (:221-227) after AbstractStepWithReRoll's keys:
    /// GOTO_LABEL_ON_FAILURE, THROWN_PLAYER_ID, IGNORE.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("ignore".into(), self.ignore.into());
    }

    /// Java bb2020.move.StepPickUp `initFrom` (:230-238): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_FAILURE, THROWN_PLAYER_ID, IGNORE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        self.ignore = j.bool("ignore");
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
            // UseReRoll { true } and any other command (e.g. PickUpChoice) → execute
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::FollowupChoice(v) => { self.ignore = !v; true }
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepPickUp {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.ignore {
            return StepOutcome::next();
        }

        // Java: player = isProvided(thrownPlayerId) ? getPlayerById(thrownPlayerId) : actingPlayer
        let player_id = self.thrown_player_id.clone()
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
                // Java: the doPickUp=false branch publishes END_TURN unconditionally (the
                // pickUp() FAILURE case checks preventPickup).
                return self.fail_pick_up(game, &player_id, false);
            }
            // Roll was reset to 0 when the re-roll offer was issued; a fresh d6 is rolled below
        }

        self.pick_up(game, rng, player_id)
    }

    fn pick_up(&mut self, game: &mut Game, rng: &mut GameRng, player_id: Option<String>) -> StepOutcome {
        // Java: pickUp(player) checks prevent skills first, before rolling, and treats
        // it as an ordinary FAILURE.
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
                // Java: mechanic.minimumRollPickup(player, pickupModifiers)
                let min = PickupModifierFactory::minimum_roll(player.agility as i32, &all);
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
            use ffb_model::report::mixed::report_pickup_roll::ReportPickupRoll;
            game.report_list.add(ReportPickupRoll::new(
                player_id.clone(),
                successful,
                self.roll,
                minimum_roll,
                re_rolled,
                mod_names,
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
            // Coverage: `GameEvent::BallPickedUp` had no construction site anywhere in the engine,
            // so a successful pick-up reported the ROLL but never the ball changing hands — 4,362
            // pickup rolls per 8,700 games, and `ball_picked_up` read 0. Report-only.
            let picked_up = ffb_model::events::GameEvent::BallPickedUp {
                player_id: player_id.clone().unwrap_or_default(),
                coord: game.field_model.ball_coordinate.unwrap_or(ffb_model::types::FieldCoordinate::new(-1, -1)),
            };
            return StepOutcome::next().with_event(roll_event).with_event(picked_up);
        }

        // Failure path — attempt re-roll if first failure
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "PICKUP").unwrap_or(false);

        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("PICKUP"));

            // Java :198 `UtilCards.getRerollSource(player, PICK_UP)` -- the PICK-UP player, who is
            // not the acting player when Raiding Party moves a team-mate onto the ball (gnome v
            // dwarf bb2020 seed 1055111: the moved player's Sure Hands was never consulted).
            let skill_source = player_id.as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| find_player_reroll_source(p, game.rules, "PICKUP"));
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

            // Java :204 `askForReRollIfAvailable(gameState, player, …)`: the PLAYER overload.
            if let Some(prompt) = ask_for_reroll_if_available_for(game, player_id.as_deref(), "PICKUP", minimum_roll, false) {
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
    /// Java bb2020, both branches: FEEDING_ALLOWED false, END_TURN true, mode FAILED_PICK_UP, and
    /// ALWAYS `GOTO fGotoLabelOnFailure`. Only the `case FAILURE` branch skips END_TURN for a
    /// preventPickup player (`consider_prevent_pickup`); the `doPickUp = false` branch does not
    /// check preventPickup at all.
    fn fail_pick_up(&self, game: &Game, player_id: &Option<String>, consider_prevent_pickup: bool) -> StepOutcome {
        let prevent_pickup = consider_prevent_pickup
            && player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.has_skill_property(NamedProperties::PREVENT_PICKUP))
                .unwrap_or(false);
        let label = self.goto_label_on_failure.clone();
        let mut out = StepOutcome::goto(&label).publish(StepParameter::FeedingAllowed(false));
        if !prevent_pickup {
            out = out.publish(StepParameter::EndTurn(true));
        }
        out.publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp))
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
        Game::new(home, away, Rules::Bb2020)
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

    /// Java StepFactory: a BB2020 game builds `bb2020.move.StepPickUp`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::PickUp, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::move_::step_pick_up::"));
    }

    /// Java bb2020 setParameter knows FOLLOWUP_CHOICE only: the bb2025 Trickster keys
    /// (PICK_UP_OPTIONAL, PLAYER_ON_BALL_ID, ATTEMPT_PICK_UP) are not parameters of this class.
    #[test]
    fn the_bb2025_pick_up_keys_are_not_parameters() {
        let mut step = StepPickUp::new("fail".into());
        assert!(!step.set_parameter(&StepParameter::PickUpOptional(true)));
        assert!(!step.set_parameter(&StepParameter::AttemptPickUp(true)));
        assert!(!step.set_parameter(&StepParameter::PlayerOnBallId("x".into())));
    }

    /// Java bb2020 `case FAILURE`: a player who cannot hold the ball fails without a roll and the
    /// step ALWAYS goes to the failure label; END_TURN is published unless the player has
    /// preventPickup (bb2025 continues with NEXT_STEP for a preventPickup player).
    #[test]
    fn a_no_hands_player_fails_to_the_label_without_a_roll() {
        let mut game = make_game();
        game.home_playing = true;
        add_player_at_ball_with_skill(&mut game, "p1", SkillId::NoHands);
        let mut step = StepPickUp::new("fail".into());
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 0, "a prevented pick-up rolls nothing");
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
        let prevent_pickup = game.player("p1").unwrap().has_skill_property(NamedProperties::PREVENT_PICKUP);
        assert_eq!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))), !prevent_pickup);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::FeedingAllowed(false))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp))));
    }

    /// Java bb2020 `StepPickUp` :118 (`player` = THROWN_PLAYER_ID's player when provided) and
    /// :198 `UtilCards.getRerollSource(player, PICK_UP)`: the pick-up player's own Sure Hands
    /// re-rolls the failed pick-up even when someone else is the acting player (Raiding Party
    /// moving a team-mate onto the ball, gnome v dwarf seed 1055111). No team re-roll is offered.
    #[test]
    fn a_moved_team_mate_re_rolls_his_pick_up_with_his_own_sure_hands() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player_at_ball_with_skill(&mut game, "p1", SkillId::SureHands);
        game.team_home.players.push(Player { id: "raider".into(), ..game.team_home.players[0].clone() });
        game.team_home.players.last_mut().unwrap().starting_skills.clear();
        game.field_model.set_player_coordinate("raider", FieldCoordinate::new(7, 7));
        game.acting_player.player_id = Some("raider".into());
        let mut step = StepPickUp::new("fail".into());
        step.thrown_player_id = Some("p1".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none(), "the skill re-roll is automatic, no team re-roll offer");
        let source = step.re_roll_state.re_roll_source.as_ref().map(|s| s.name.clone());
        assert_eq!(source.as_deref(), Some("SureHands"));
        assert_eq!(game.turn_data_home.rerolls, 1, "the team re-roll is untouched");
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
