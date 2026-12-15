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
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (n239 / n240, 1121 StepPickUp.java:75-77): the 1121 rescue
    /// flow runs (bb2025 from the switch on); its keys are written only then.
    rework: bool,
    /// 1121 `reRollUsed`.
    re_roll_used: bool,
    /// 1121 `awaitingRescue`.
    awaiting_rescue: bool,
    /// 1121 `selectedModifierSkills`.
    selected_modifier_skills: Vec<ffb_model::enums::SkillId>,
    /// Rust bridge: the re-roll skill the open rescue dialog offered without a team re-roll.
    offered_re_roll_skill: Option<ffb_model::enums::SkillId>,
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
            rework: false,
            re_roll_used: false,
            awaiting_rescue: false,
            selected_modifier_skills: Vec::new(),
            offered_re_roll_skill: None,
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
        // 1121 toJsonValue (:352-368): PICKUP_ROLL, RE_ROLL_USED, AWAITING_RESCUE,
        // SELECTED_AGILITY_MODIFIER_SKILLS.
        if self.rework {
            obj.insert("pickupRoll".into(), self.roll.into());
            obj.insert("reRollUsed".into(), self.re_roll_used.into());
            obj.insert("awaitingRescue".into(), self.awaiting_rescue.into());
            obj.insert("selectedAgilityModifierSkills".into(), serde_json::Value::Array(
                self.selected_modifier_skills.iter().map(|s| serde_json::Value::from(s.category_and_name_for(_rules).1)).collect()));
        }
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
        // 1121 initFrom (:371-396).
        if obj.contains_key("awaitingRescue") || obj.contains_key("pickupRoll") {
            self.rework = true;
            self.roll = obj.get("pickupRoll").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            self.re_roll_used = j.bool("reRollUsed");
            self.awaiting_rescue = j.bool("awaitingRescue");
            self.selected_modifier_skills = obj.get("selectedAgilityModifierSkills").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str())
                    .filter_map(|n| ffb_model::factory::skill_factory::SkillFactory::for_name_in(_rules, n)).collect())
                .unwrap_or_default();
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if Self::rework_on(game) {
            return self.handle_command_1121(action, game, rng);
        }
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
    /// §U1.5 OPTIONAL_DODGE_MODIFIERS: the 1121 bb2025 StepPickUp (n239 2717f2c61 with n240
    /// 8e93330c3: no stalling check, Sure Hands used by itself when no modifier option exists).
    fn rework_on(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
    }

    fn pickup_player_id(&self, game: &Game) -> Option<String> {
        self.override_player_id.clone()
            .or_else(|| self.thrown_player_id.clone())
            .or_else(|| game.acting_player.player_id.clone())
    }

    /// 1121 `handleCommand` (:145-188): CLIENT_RE_ROLL_MODIFIER_CHOICE selects the skills (marked
    /// used, ReportSkillUse ADD_AGILITY_MODIFIER) and re-evaluates the kept die; CLIENT_USE_RE_ROLL
    /// (AbstractStepWithReRoll) sets the source; CLIENT_PICK_UP_CHOICE as before. The accepted-
    /// answer checks (:152-159) are command validation (n271).
    fn handle_command_1121(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::ReRollModifierChoice { skills, .. } => {
                let pid = self.pickup_player_id(game).unwrap_or_default();
                for skill in skills {
                    if !self.selected_modifier_skills.contains(skill) {
                        self.selected_modifier_skills.push(*skill);
                    }
                    crate::step::util_server_steps::mark_skill_used(game, &pid, *skill);
                    game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                        Some(pid.clone()), *skill, true, ffb_model::model::skill_use::SkillUse::ADD_AGILITY_MODIFIER));
                }
                self.awaiting_rescue = false;
                self.execute_step(game, rng)
            }
            // AbstractStepWithReRoll CLIENT_USE_RE_ROLL: the source the command names (driver:
            // skill / Mascot / Pro); a bare accept is the offered team re-roll, else the offered
            // re-roll skill (as bb2025 StepMoveDodge's 1121 port).
            Action::UseReRoll { use_reroll } => {
                self.re_roll_state.re_roll_source = if *use_reroll {
                    Some(game.command_re_roll_source.clone().unwrap_or_else(|| {
                        match self.offered_re_roll_skill.take() {
                            Some(skill) => ReRollSource::new(format!("{:?}", skill)),
                            None => ReRollSource::new("TRR"),
                        }
                    }))
                } else {
                    None
                };
                self.execute_step(game, rng)
            }
            Action::PickUpChoice { pick_up } => {
                self.attempt_pick_up = *pick_up;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    /// The re-roll skill a dialog offered without a team re-roll (a bare accept then names it).
    fn note_offer(&mut self, prompt: &ffb_model::prompts::AgentPrompt) {
        self.offered_re_roll_skill = match prompt {
            ffb_model::prompts::AgentPrompt::ReRollOffer { re_roll_skill: Some(skill), team_re_roll_option: false, .. } =>
                Some(*skill),
            _ => None,
        };
    }

    /// 1121 `executeStep` (:190-263).
    fn execute_step_1121(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.rework = true;
        self.secure_the_ball = game.acting_player.player_action == Some(PlayerAction::SecureTheBall);
        if self.optional_pick_up && !self.attempt_pick_up {
            return StepOutcome::next();
        }
        let player_id = self.pickup_player_id(game);
        let is_pick_up = {
            let coord = player_id.as_deref().and_then(|id| game.field_model.player_coordinate(id));
            !self.ignore && game.field_model.ball_in_play && game.field_model.ball_moving
                && coord.is_some() && coord == game.field_model.ball_coordinate
        };
        if player_id.as_deref().and_then(|id| game.player(id)).is_none() || !is_pick_up {
            return StepOutcome::next();
        }
        let pid = player_id.clone().unwrap_or_default();
        let has_tacklezones = game.field_model.player_state(&pid).map(|s| s.has_tacklezones()).unwrap_or(true);
        if !has_tacklezones {
            let acting_team_has_player = game.active_team().has_player(&pid);
            let has_prevent = game.player(&pid).map(|p| p.has_skill_property(NamedProperties::PREVENT_PICKUP)).unwrap_or(false);
            let mut out = StepOutcome::goto(&self.goto_label_on_failure.clone())
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::FailedPickUp));
            if acting_team_has_player && !has_prevent {
                out = out.publish(StepParameter::EndTurn(true));
            }
            return out;
        }
        if self.awaiting_rescue {
            self.awaiting_rescue = false;
            let used = !self.re_roll_used && self.re_roll_state.re_roll_source.clone()
                .map(|s| use_reroll(game, &s, &pid, rng)).unwrap_or(false);
            if !used {
                return self.fail_pick_up(game, &player_id, false);
            }
            self.re_roll_used = true;
            self.roll = 0;
        }
        self.pick_up_1121(game, rng, &pid)
    }

    /// 1121 `pickUp` (:282-315) and the SUCCESS / FAILURE arms of `executeStep` (:224-247).
    fn pick_up_1121(&mut self, game: &mut Game, rng: &mut GameRng, pid: &str) -> StepOutcome {
        use crate::util::pickup_modifier_selection_service as pms;
        let player_id = Some(pid.to_string());
        let prevent = game.player(pid).map(|p| p.has_skill_property(NamedProperties::PREVENT_HOLD_BALL)
            || p.has_skill_property(NamedProperties::PREVENT_PICKUP)).unwrap_or(false);
        if prevent {
            return self.fail_pick_up(game, &player_id, true);
        }
        let modifiers = pms::find_modifiers(game, pid, &self.selected_modifier_skills);
        let minimum_roll = pms::minimum_roll(game, pid, self.secure_the_ball, &modifiers);
        let do_roll = self.roll == 0;
        if do_roll {
            self.roll = rng.d6();
        }
        let successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);
        let mut events = Vec::new();
        if do_roll {
            use ffb_model::report::bb2025::report_pickup_roll::ReportPickupRoll;
            game.report_list.add(ReportPickupRoll::new(player_id.clone(), successful, self.roll, minimum_roll,
                self.re_roll_used, modifiers.iter().map(|m| m.name.clone()).collect(), self.secure_the_ball));
            events.push(ffb_model::events::GameEvent::PickupRoll {
                player_id: pid.to_string(), target: minimum_roll, roll: self.roll, success: successful,
                rerolled: self.re_roll_used,
            });
        }
        let mut out = if successful {
            game.field_model.ball_moving = false;
            game.step_sound = Some(ffb_model::model::SoundId::PICKUP);
            let mut out = StepOutcome::next().with_event(ffb_model::events::GameEvent::BallPickedUp {
                player_id: pid.to_string(),
                coord: game.field_model.ball_coordinate.unwrap_or(ffb_model::types::FieldCoordinate::new(-1, -1)),
            });
            if self.secure_the_ball {
                out = out.publish(StepParameter::EndPlayerAction(true));
            }
            out
        } else {
            match self.offer_rescue(game, rng, pid, minimum_roll) {
                Ok(prompt) => StepOutcome::cont().with_prompt(prompt),
                Err(Some(out)) => out,
                Err(None) => self.fail_pick_up(game, &player_id, true),
            }
        };
        for (i, e) in events.into_iter().enumerate() {
            out.events.insert(i, e);
        }
        out
    }

    /// 1121 `offerRescue` (:317-347): Ok(prompt) = WAITING_FOR_RE_ROLL; Err(Some) = the outcome of
    /// the automatic Sure Hands re-roll; Err(None) = FAILURE.
    fn offer_rescue(&mut self, game: &mut Game, rng: &mut GameRng, pid: &str, minimum_roll: i32)
        -> Result<ffb_model::prompts::AgentPrompt, Option<StepOutcome>>
    {
        use crate::util::pickup_modifier_selection_service as pms;
        use ffb_model::model::re_rolled_action::ReRolledAction;
        self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("PICKUP"));
        let prompt = if self.secure_the_ball {
            // 1121 :320-323: the player overload of askForReRollIfAvailable. §U1.5
            // SECURE_THE_BALL_IGNORES_SURE_HANDS (n369 ab1d426db, head :323-328): a ReRollRequest
            // ignoring only the canRerollPickUp skill (Sure Hands).
            if self.re_roll_used {
                None
            } else if game.server_revision.is_on(ffb_model::model::server_revision::sw::SECURE_THE_BALL_IGNORES_SURE_HANDS) {
                crate::step::util_server_re_roll::ask_for_reroll_if_available_request(
                    game, pid, "PICKUP", minimum_roll, false, &[ffb_model::enums::SkillId::SureHands])
            } else {
                ask_for_reroll_if_available_for(game, Some(pid), "PICKUP", minimum_roll, false)
            }
        } else {
            let options = pms::find_options(game, pid, self.roll);
            let is_acting = game.acting_player.player_id.as_deref() == Some(pid);
            let skill_re_roll = if self.re_roll_used {
                None
            } else if is_acting {
                crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(game, "PICKUP", &[])
            } else {
                game.player(pid).and_then(|p| find_player_reroll_source(p, game.rules, "PICKUP"))
            };
            if options.is_empty() {
                if let Some(source) = skill_re_roll.clone() {
                    self.re_roll_state.re_roll_source = Some(source.clone());
                    if use_reroll(game, &source, pid, rng) {
                        self.re_roll_used = true;
                        self.roll = 0;
                        return Err(Some(self.pick_up_1121(game, rng, pid)));
                    }
                    return Err(None);
                }
            }
            let combinations = pms::find_combinations(game, pid);
            let skill = skill_re_roll.and_then(|src| game.player(pid)
                .and_then(|p| p.all_skill_ids().find(|id| format!("{:?}", id) == src.name)));
            crate::step::util_server_re_roll::ask_for_re_roll_modifier_choice_for(
                game, pid, "PICKUP", minimum_roll, skill, &[], None, self.roll, options, combinations,
                !self.re_roll_used)
        };
        self.awaiting_rescue = prompt.is_some();
        match prompt {
            Some(p) => {
                self.note_offer(&p);
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                Ok(p)
            }
            None => Err(None),
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if Self::rework_on(game) {
            return self.execute_step_1121(game, rng);
        }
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
        // The 3.2.0 step: OPTIONAL_DODGE_MODIFIERS reworks it (`optional_pickup_modifiers` tests).
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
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


/// §U1.5 OPTIONAL_DODGE_MODIFIERS (n239 2717f2c61, n240 8e93330c3; 1121 bb2025 StepPickUp) and
/// SECURE_THE_BALL_IGNORES_SURE_HANDS (n369 ab1d426db, head).
#[cfg(test)]
mod optional_pickup_modifiers {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    use ffb_model::enums::{Rules, SkillId, TurnMode};
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn game_at(rev: ServerRevision, skills: &[SkillId]) -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = rev;
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), agility: 3,
            starting_skills: skills.iter().map(|s| SkillWithValue { skill_id: *s, value: None }).collect(),
            ..Default::default()
        });
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game
    }

    fn pickup_rolls(game: &Game) -> usize {
        game.report_list.get_reports().iter()
            .filter(|r| r.get_id() == ffb_model::report::report_id::ReportId::PICK_UP_ROLL).count()
    }

    /// 3.2.0 StepPickUp.java:256 asks with the reRollProperties dialog; 1121 offerRescue
    /// (:325-345) asks with reRollModifierChoice (ReRollModifierChoiceDialogParameterFactory).
    #[test]
    fn a_failed_pick_up_is_asked_in_the_modifier_choice_dialog_from_the_switch_on() {
        // A preset die is reported by 3.2.0 (StepPickUp.java:243) but not by 1121, which reports
        // only a rolled die (`if (doRoll)`, 1121 StepPickUp.java:300-308).
        for (rev, modifier_choice, reports) in [(ServerRevision::base(), false, 2), (ServerRevision::at("1121").unwrap(), true, 1)] {
            let mut game = game_at(rev, &[]);
            game.turn_data_home.rerolls = 1;
            let mut step = StepPickUp::new("fail".into());
            step.roll = 1;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::Continue, "{rev:?}");
            assert_eq!(matches!(game.dialog_parameter, Some(DialogParameter::ReRollModifierChoice(_))), modifier_choice, "{rev:?}");
            // the accepted team re-roll rolls a fresh die; one more pick-up report
            game.dialog_parameter = None;
            step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(4));
            assert_eq!(pickup_rolls(&game), reports, "{rev:?}");
        }
    }

    /// 1121 offerRescue :326-336 (n240): with no modifier option Sure Hands re-rolls by itself.
    #[test]
    fn sure_hands_re_rolls_by_itself_without_a_modifier_option() {
        let mut game = game_at(ServerRevision::at("1121").unwrap(), &[SkillId::SureHands]);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none());
        assert_eq!(pickup_rolls(&game), 1);
        assert!(step.re_roll_used);
    }

    /// 1121 bb2025 ConsummateProfessional.java:44-49 + PickupModifierSelectionService: a pick-up
    /// failed by one is rescued by the optional -1; the choice marks the skill used, reports
    /// ADD_AGILITY_MODIFIER and re-evaluates the same die (no new roll, no new roll report).
    #[test]
    fn consummate_professional_rescues_the_kept_die() {
        let mut game = game_at(ServerRevision::at("1121").unwrap(), &[SkillId::ConsummateProfessional]);
        let mut step = StepPickUp::new("fail".into());
        step.roll = 2; // minimum 3
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollModifierChoice(p)) => {
                assert_eq!(p.modifier_options.len(), 1);
                assert_eq!(p.modifier_options[0].get_skills(), &[SkillId::ConsummateProfessional]);
            }
            other => panic!("expected the modifier choice dialog, got {other:?}"),
        }
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::ReRollModifierChoice {
            player_id: Some("p1".into()), skills: vec![SkillId::ConsummateProfessional], re_rolled_action: None,
        }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, 0);
        assert!(!game.field_model.ball_moving);
        assert_eq!(pickup_rolls(&game), 0);
        assert!(game.acting_player.used_skills.contains(&SkillId::ConsummateProfessional)
            || game.player("p1").unwrap().used_skills.contains(&SkillId::ConsummateProfessional));
    }

    /// 1121 toJsonValue / initFrom (:352-396): the kept die, reRollUsed, awaitingRescue and the
    /// selected skills round-trip; 3.2.0 writes none of the keys.
    #[test]
    fn the_rescue_state_round_trips_in_json() {
        let mut step = StepPickUp::new("fail".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("pickupRoll"));
        step.rework = true;
        step.roll = 2;
        step.re_roll_used = true;
        step.awaiting_rescue = true;
        step.selected_modifier_skills = vec![SkillId::SureHands];
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepPickUp::new("fail".into());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.rework && back.re_roll_used && back.awaiting_rescue);
        assert_eq!(back.roll, 2);
        assert_eq!(back.selected_modifier_skills, vec![SkillId::SureHands]);
    }

    /// 1121 :320-323 the Secure the Ball prompt offers Sure Hands (RE_ROLL_SKILL_ALWAYS_RESOLVED);
    /// head :323-328 ignores it, so with no team re-roll nothing is asked.
    #[test]
    fn secure_the_ball_ignores_sure_hands_from_the_switch_on() {
        for (rev, asked) in [(ServerRevision::at("1121").unwrap(), true), (ServerRevision::newest(), false)] {
            let mut game = game_at(rev, &[SkillId::SureHands]);
            game.acting_player.player_action = Some(PlayerAction::SecureTheBall);
            let mut step = StepPickUp::new("fail".into());
            step.roll = 1;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.prompt.is_some(), asked, "{rev:?}");
            if !asked {
                assert_eq!(out.action, StepAction::GotoLabel);
            }
        }
    }
}
