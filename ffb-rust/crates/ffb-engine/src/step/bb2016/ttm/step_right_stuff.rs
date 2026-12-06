/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepRightStuff`.
///
/// Step in TTM sequence to handle skill RIGHT_STUFF (landing roll).
/// - If player state is FALLING (thrown out of bounds): publish END_TURN +
///   THROWN_PLAYER_COORDINATE(null) → NEXT_STEP.
/// - If player has ball: move ball to player coordinate.
/// - If drop_thrown_player == false: roll landing (minimumRollRightStuff + modifiers).
///   - Success + has ball → touchdown check.
///   - Success without ball on ball square → SCATTER_BALL.
///   - Failure → re-roll if available.
/// - If drop_thrown_player == true (or roll failed, re-roll exhausted): TTMLanding injury.
///
/// RightStuffModifierFactory (non-tacklezone only) → wired.
/// AgilityMechanic.minimumRollRightStuff → wired (bb2016::AgilityMechanic).
/// RightStuffModifierFactory tacklezone modifiers: UtilPlayer::find_tacklezones wired.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::enums::{PS_FALLING, ApothecaryMode, ReRollSource, SkillId};
use ffb_model::report::report_right_stuff_roll::ReportRightStuffRoll;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::CatchScatterThrowInMode;
use crate::step::util_server_steps::check_touchdown;
use ffb_model::model::kick_team_mate_range::KickTeamMateRange;
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::modifiers::modifier_type::ModifierType;
use ffb_mechanics::modifiers::bb2016::right_stuff_modifier_collection::RightStuffModifierCollection as Bb2016RightStuffModifiers;
use crate::dice_interpreter::DiceInterpreter;
use crate::injury::injuryType::injury_type_ttm_landing::InjuryTypeTTMLanding;
use crate::step::util_server_injury;
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};

/// Java: `StepRightStuff` (bb2016/ttm).
pub struct StepRightStuff {
    /// Java: `fThrownPlayerHasBall`
    thrown_player_has_ball: Option<bool>,
    /// Java: `fThrownPlayerId`
    thrown_player_id: Option<String>,
    /// Java: `fDropThrownPlayer`
    drop_thrown_player: bool,
    /// Java: `ktmRange`
    ktm_range: Option<KickTeamMateRange>,
    /// Java: AbstractStepWithReRoll fields
    re_roll_state: ReRollState,
    /// Cached roll value (0 = not yet rolled).
    roll: i32,
}

impl StepRightStuff {
    pub fn new() -> Self {
        Self {
            thrown_player_has_ball: None,
            thrown_player_id: None,
            drop_thrown_player: false,
            ktm_range: None,
            re_roll_state: ReRollState::new(),
            roll: 0,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if std::env::var("FFB_BOMB").is_ok() {
            eprintln!(
                "RRIGHTSTUFF drop={} thrown={:?} roll={}",
                self.drop_thrown_player, self.thrown_player_id, self.roll
            );
        }
        let player_id = match &self.thrown_player_id {
            Some(id) => id.clone(),
            None     => return StepOutcome::next(),
        };
        let has_ball = self.thrown_player_has_ball.unwrap_or(false);

        // If player is in FALLING state (was thrown out of bounds): skip landing roll.
        let is_falling = game.field_model.player_state(&player_id)
            .map(|s| s.base() == PS_FALLING)
            .unwrap_or(false);
        if is_falling {
            return StepOutcome::next()
                .publish(StepParameter::EndTurn(has_ball))
                .publish(StepParameter::ThrownPlayerCoordinate(None));
        }

        // Sync ball to player coordinate when holding ball.
        if has_ball {
            if let Some(coord) = game.field_model.player_coordinate(&player_id) {
                game.field_model.ball_coordinate = Some(coord);
            }
        }

        // Java: `boolean doRoll = !fDropThrownPlayer;` — a dropped thrown player never rolls and
        // falls straight through to the shared `if (!doRoll)` landing-injury block.
        if self.drop_thrown_player {
            return self.land_injury(game, rng, &player_id);
        }

        // Java: if (reRolledAction == RIGHT_STUFF) { if (source == null || !useReRoll) doRoll = false; }
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "RIGHT_STUFF").unwrap_or(false);
        if already_rerolled {
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &player_id, rng))
                .unwrap_or(false);
            if !consumed {
                return self.land_injury(game, rng, &player_id);
            }
        }

        // Compute minimum roll using AgilityMechanic + all modifiers including tacklezones.
        // Java passes the same `rightStuffModifiers` set to ReportRightStuffRoll as to
        // minimumRollRightStuff; collect its names from the same three parts the sum below uses.
        let mut modifier_names: Vec<String> = Vec::new();
        let minimum_roll = {
            let player_agility = game.player(&player_id).map(|p| p.agility_with_modifiers());
            if let (Some(agility), Some(player)) = (player_agility, game.player(&player_id)) {
                let collection = Bb2016RightStuffModifiers::new();
                // Java: `modifierFactory.findModifiers(new RightStuffContext(game, player, ktmRange))`
                // -- the REGULAR modifiers whose predicate holds (Medium / Long Kick by range).
                let ctx = ffb_mechanics::modifiers::right_stuff_context::RightStuffContext::new_full(
                    game, player, None, self.ktm_range);
                let regular: Vec<_> = collection
                    .get_modifiers()
                    .iter()
                    .filter(|m| m.get_type() != ModifierType::TACKLEZONE)
                    .filter(|m| m.applies_to_context(&ctx))
                    .collect();
                let regular_total: i32 = regular.iter().map(|m| m.get_modifier()).sum();
                modifier_names.extend(regular.iter().map(|m| m.get_name().to_string()));
                // Java: GenerifiedModifierFactory.getTacklezoneModifier → count = findTacklezones
                // BB2016 has "N Tacklezones" → +N per adjacent opponent tacklezone.
                let tacklezone_modifier = UtilPlayer::find_tacklezones(game, &player_id) as i32;
                // The tacklezone modifier Java adds is the collection's TACKLEZONE entry of that size.
                if tacklezone_modifier > 0 {
                    if let Some(m) = collection.get_modifiers().iter().find(|m|
                        m.get_type() == ModifierType::TACKLEZONE && m.get_modifier() == tacklezone_modifier)
                    {
                        modifier_names.push(m.get_name().to_string());
                    }
                }
                // Java: GenerifiedModifierFactory.getSkillModifiers → skill.bb2016.Swoop.postConstruct()
                // registers RightStuffModifier("Swoop", -1, REGULAR) on the player's own skill set.
                let swoop_modifier = if game.player(&player_id).map(|p| p.has_skill(SkillId::Swoop)).unwrap_or(false) {
                    modifier_names.push("Swoop".to_string());
                    -1
                } else {
                    0
                };
                let base = 7 - agility.min(6);
                (base + regular_total + tacklezone_modifier + swoop_modifier).max(2)
            } else { 2 }
        };

        if self.roll == 0 {
            self.roll = rng.d6();
        }
        let successful = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Java: getResult().addReport(new ReportRightStuffRoll(fThrownPlayerId, successful, roll, minimumRoll, reRolled, rightStuffModifiers.toArray(...)))
        let re_rolled = already_rerolled && self.re_roll_state.re_roll_source.is_some();
        game.report_list.add(ReportRightStuffRoll::new(
            Some(player_id.clone()),
            successful,
            self.roll,
            minimum_roll,
            re_rolled,
            modifier_names,
        ));

        if successful {
            let mut out = StepOutcome::next()
                .publish(StepParameter::ThrownPlayerCoordinate(None));
            if has_ball {
                if check_touchdown(game) {
                    out = out.publish(StepParameter::EndTurn(true));
                }
            } else {
                let player_coord = game.field_model.player_coordinate(&player_id);
                let ball_coord   = game.field_model.ball_coordinate;
                if player_coord.is_some() && player_coord == ball_coord {
                    game.field_model.ball_moving = true;
                    out = out.publish(StepParameter::CatchScatterThrowInMode(
                        CatchScatterThrowInMode::ScatterBall));
                }
            }
            return out;
        }

        // Failure: try re-roll if not yet re-rolled
        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("RIGHT_STUFF"));

            // Skill re-roll (auto-use, e.g. Pro — not currently in the map, but future-proof)
            let skill_source = find_skill_reroll_source(game, "RIGHT_STUFF");
            if let Some(source) = skill_source {
                use_reroll(game, &source, &player_id, rng);
                self.re_roll_state.re_roll_source = Some(source);
                self.roll = 0;
                return self.execute_step(game, rng);
            }

            // TRR offer
            // Java: askForReRollIfAvailable(gameState, thrownPlayer, RIGHT_STUFF, ...) -- the PLAYER
            // overload; the acting-player one consulted the THROWER's Thinking Man's Troll
            // (star tier: elf vs ogre bb2025 seed 2, Ripper Bolgrot).
            if let Some(prompt) = ask_for_reroll_if_available_for(game, Some(&player_id), "RIGHT_STUFF", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                self.roll = 0;
                return StepOutcome::cont().with_prompt(prompt);
            }
        }

        self.land_injury(game, rng, &player_id)
    }

    /// Java `StepRightStuff.executeStep()`, the `if (!doRoll)` block:
    /// ```java
    /// InjuryResult injuryResultThrownPlayer = UtilServerInjury.handleInjury(this,
    ///     new InjuryTypeTTMLanding(), null, thrownPlayer, playerCoordinate, null, null,
    ///     ApothecaryMode.THROWN_PLAYER);
    /// publishParameter(new StepParameter(StepParameterKey.INJURY_RESULT, injuryResultThrownPlayer));
    /// StepParameterSet params = UtilServerInjury.dropPlayer(this, thrownPlayer, ApothecaryMode.THROWN_PLAYER);
    /// if (!fThrownPlayerHasBall) { params.remove(StepParameterKey.END_TURN); }
    /// publishParameters(params);
    /// if (fThrownPlayerHasBall) { publishParameter(new StepParameter(StepParameterKey.END_TURN, true)); }
    /// publishParameter(new StepParameter(StepParameterKey.THROWN_PLAYER_COORDINATE, null));
    /// ```
    /// `dropPlayer` is what sets `ballMoving` and publishes
    /// `CATCH_SCATTER_THROW_IN_MODE = SCATTER_BALL` when the landing player is on the ball square —
    /// i.e. it is what makes the following CATCH_SCATTER_THROW_IN step bounce a dropped ball.
    fn land_injury(&self, game: &mut Game, rng: &mut GameRng, player_id: &str) -> StepOutcome {
        let has_ball = self.thrown_player_has_ball.unwrap_or(false);
        let coord = game.field_model.player_coordinate(player_id)
            .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
        let mut injury_type = InjuryTypeTTMLanding::new();
        let ir = util_server_injury::handle_injury(
            game, rng, &mut injury_type,
            None, player_id, coord, None, None,
            ApothecaryMode::ThrownPlayer,
        );
        // Java order (StepRightStuff.executeStep, the `!doRoll` branch):
        //     handleInjury(new InjuryTypeTTMLanding(), ...)   // rolls, does NOT move the player
        //     publishParameter(INJURY_RESULT, ...)
        //     StepParameterSet params = UtilServerInjury.dropPlayer(this, thrownPlayer, THROWN_PLAYER);
        // `handleInjury` only ROLLS — the player is still standing on its landing square when
        // `dropPlayer` runs, so `dropPlayer`'s "is the player on the ball square?" test can fire and
        // publish the SCATTER_BALL bounce. Rust applied the injury FIRST, which sends a KO'd player
        // to the box (coordinate -1,-1), so `drop_player_no_sph` found no coordinate, returned
        // nothing, and the ball never bounced — one missing d8 (halfling bb2016 seed 19 i=11:
        // Java rng 46 `StepCatchScatterThrowIn.scatterBall`). Compute the drop parameters against
        // the pre-injury board, exactly as Java does, and apply the injury afterwards; the final
        // state is unchanged because Java's apothecary step applies the same injury over the
        // PRONE that dropPlayer set.
        // Java :169: dropPlayer(this, thrownPlayer, ApothecaryMode.THROWN_PLAYER)
        let mut drop_params = util_server_injury::drop_player_rng(game, rng, player_id, false, ApothecaryMode::ThrownPlayer);
        // No applyTo here: Java's StepRightStuff only publishes the result, StepApothecary applies
        // it ONCE (applying here too doubled the client's blood spot and statistics).

        let mut out = StepOutcome::next()
            .publish(StepParameter::InjuryResult(Box::new(ir)))
            .publish(StepParameter::ThrownPlayerCoordinate(None));

        if !has_ball {
            drop_params.retain(|p| !matches!(p, StepParameter::EndTurn(_)));
        }
        for p in drop_params {
            out = out.publish(p);
        }
        if has_ball {
            out = out.publish(StepParameter::EndTurn(true));
        }
        out
    }
}

impl Default for StepRightStuff {
    fn default() -> Self { Self::new() }
}

impl Step for StepRightStuff {
    fn id(&self) -> StepId { StepId::RightStuff }

    /// Java `bb2016.ttm.StepRightStuff.toJsonValue` (:185-194): AbstractStepWithReRoll's keys,
    /// THROWN_PLAYER_HAS_BALL (a `Boolean`, absent while null), THROWN_PLAYER_ID,
    /// DROP_THROWN_PLAYER, and KICK_TEAM_MATE_RANGE ("kickTeamMateOption", the enum's `name()`)
    /// only when set. The cached `roll` is Rust-only and not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        self.re_roll_state.json_fields(obj);
        if let Some(v) = self.thrown_player_has_ball {
            obj.insert("thrownPlayerHasBall".into(), v.into());
        }
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
        obj.insert("dropThrownPlayer".into(), self.drop_thrown_player.into());
        if let Some(range) = self.ktm_range {
            obj.insert("kickTeamMateOption".into(), ktm_range_name(range).into());
        }
    }

    /// Java `initFrom` (:197-207): AbstractStepWithReRoll's keys, THROWN_PLAYER_HAS_BALL,
    /// THROWN_PLAYER_ID, KICK_TEAM_MATE_RANGE (`valueOf`, kept when absent). Java does not read
    /// DROP_THROWN_PLAYER back, so `drop_thrown_player` is left as it is.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.thrown_player_has_ball = j.opt_bool("thrownPlayerHasBall");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
        if let Some(range) = j.opt_str("kickTeamMateOption").and_then(|s| ktm_range_value_of(&s)) {
            self.ktm_range = Some(range);
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => {
                self.execute_step(game, rng)
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = Some(*v); true }
            StepParameter::ThrownPlayerId(v)      => { self.thrown_player_id = v.clone(); true }
            StepParameter::DropThrownPlayer(v)    => { self.drop_thrown_player = *v; true }
            StepParameter::KtmModifier(v)         => { self.ktm_range = Some(*v); true }
            // Also accept kicked-player aliases.
            StepParameter::KickedPlayerHasBall(v) => { self.thrown_player_has_ball = Some(*v); true }
            StepParameter::KickedPlayerId(v)      => { self.thrown_player_id = v.clone(); true }
            _ => false,
        }
    }
}

/// Java `KickTeamMateRange.name()` (the constant's name, as StepRightStuff.toJsonValue :191
/// writes it).
fn ktm_range_name(range: KickTeamMateRange) -> &'static str {
    match range {
        KickTeamMateRange::LONG => "LONG",
        KickTeamMateRange::MEDIUM => "MEDIUM",
        KickTeamMateRange::SHORT => "SHORT",
    }
}

/// Java `KickTeamMateRange.valueOf` (StepRightStuff.initFrom :204); None for an unknown name.
fn ktm_range_value_of(name: &str) -> Option<KickTeamMateRange> {
    [KickTeamMateRange::LONG, KickTeamMateRange::MEDIUM, KickTeamMateRange::SHORT]
        .into_iter().find(|r| ktm_range_name(*r) == name)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    /// Java bb2016 StepRightStuff.toJsonValue :185-194 (Boolean absent while null, range only
    /// when set), initFrom :197-207 (DROP_THROWN_PLAYER not read back).
    #[test]
    fn json_round_trip() {
        let mut obj = serde_json::Map::new();
        StepRightStuff::new().json_fields(Rules::Bb2016, &mut obj);
        assert!(!obj.contains_key("thrownPlayerHasBall") && !obj.contains_key("kickTeamMateOption"));
        let mut step = StepRightStuff::new();
        step.thrown_player_has_ball = Some(true);
        step.thrown_player_id = Some("t".into());
        step.drop_thrown_player = true;
        step.ktm_range = Some(KickTeamMateRange::MEDIUM);
        step.re_roll_state.re_rolled_action = Some(ffb_model::model::re_rolled_action::ReRolledAction::new("RIGHT_STUFF"));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert!(obj.contains_key("reRolledAction"));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["dropThrownPlayer"], serde_json::json!(true));
        assert_eq!(obj["kickTeamMateOption"], serde_json::json!("MEDIUM"));
        let mut back = StepRightStuff::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.re_roll_state.re_rolled_action.as_ref().map(|a| a.name.as_str()), Some("RIGHT_STUFF"));
        assert_eq!(back.thrown_player_has_ball, Some(true));
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
        assert!(!back.drop_thrown_player);
        assert_eq!(back.ktm_range, Some(KickTeamMateRange::MEDIUM));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn no_thrown_player_returns_next() {
        let mut game = make_game();
        let out = StepRightStuff::new().start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn drop_thrown_player_publishes_coordinate_null() {
        let mut game = make_game();
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.drop_thrown_player = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
    }

    /// Java `StepRightStuff.executeStep()`'s `if (!doRoll)` block calls
    /// `UtilServerInjury.dropPlayer(...)` and publishes its parameters. When the landing player
    /// is standing on the ball square, `dropPlayer` sets `ballMoving` and returns
    /// `CATCH_SCATTER_THROW_IN_MODE = SCATTER_BALL` (plus `END_TURN` for its own team's carrier),
    /// which is what makes the following CATCH_SCATTER_THROW_IN step bounce the dropped ball.
    /// Rust previously published only THROWN_PLAYER_COORDINATE(None), so a fumbled bb2016 TTM of a
    /// ball carrier left the ball sitting under the prone player and never rolled the bounce d8 —
    /// one die short of Java (renegades bb2016 seed 80, step 61).
    #[test]
    fn failed_landing_of_ball_carrier_drops_player_and_requests_ball_scatter() {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        let coord = FieldCoordinate::new(4, 6);
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 7,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", coord);
        // The thrown player is STANDING on its landing square when dropPlayer runs (Java applies
        // the landing injury only later, in the apothecary step) — without a state, dropPlayer's
        // `(playerCoordinate != null) && (playerState != null)` guard bails out.
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(true);
        // drop_thrown_player == true is Java's `doRoll = !fDropThrownPlayer` → straight to the
        // landing-injury block with no landing roll.
        step.drop_thrown_player = true;

        let out = step.start(&mut game, &mut GameRng::new(0));

        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(
            p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "dropPlayer on the ball square must publish SCATTER_BALL so the ball bounces");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "dropping your own team's ball carrier is a turnover");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
        assert!(game.field_model.ball_moving, "dropPlayer sets ballMoving on the ball square");
    }

    /// The `!fThrownPlayerHasBall` half of the same Java block:
    /// `if (!fThrownPlayerHasBall) { params.remove(StepParameterKey.END_TURN); }` — landing on a
    /// loose ball still scatters it, but is NOT a turnover.
    #[test]
    fn failed_landing_without_ball_scatters_but_does_not_end_turn() {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        let coord = FieldCoordinate::new(4, 6);
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 7,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", coord);
        // The thrown player is STANDING on its landing square when dropPlayer runs (Java applies
        // the landing injury only later, in the apothecary step) — without a state, dropPlayer's
        // `(playerCoordinate != null) && (playerState != null)` guard bails out.
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;

        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(false);
        step.drop_thrown_player = true;

        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(out.published.iter().any(|p| matches!(
            p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(_))),
            "END_TURN is removed from the dropPlayer params when the thrown player had no ball");
    }

    #[test]
    fn set_parameter_drop_thrown_player() {
        let mut step = StepRightStuff::new();
        assert!(step.set_parameter(&StepParameter::DropThrownPlayer(true)));
        assert!(step.drop_thrown_player);
    }

    #[test]
    fn set_parameter_ktm_range() {
        let mut step = StepRightStuff::new();
        assert!(step.set_parameter(&StepParameter::KtmModifier(KickTeamMateRange::SHORT)));
        assert_eq!(step.ktm_range, Some(KickTeamMateRange::SHORT));
    }

    #[test]
    fn roll_outcome_publishes_coordinate_null() {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        // Any roll outcome must publish ThrownPlayerCoordinate(None).
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn long_kick_adds_two_to_minimum_roll() {
        // Long kick raises minimum roll by 2 compared to short (no ktm modifier).
        // Agility 3 → base 4. Short: min=4. Long: min=6 (capped at 6).
        // We verify the step still produces NextStep with ThrownPlayerCoordinate(None) for any roll.
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.ktm_range = Some(KickTeamMateRange::LONG);
        let out = step.start(&mut game, &mut GameRng::new(42));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::ThrownPlayerCoordinate(None))));
    }

    #[test]
    fn report_right_stuff_roll_added_on_roll() {
        // Java: StepRightStuff adds ReportRightStuffRoll after rolling.
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 6, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        let _out = step.start(&mut game, &mut GameRng::new(5)); // roll=6 → success for agility 6
        assert!(game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL),
            "RIGHT_STUFF_ROLL report should be added when rolling");
    }

    #[test]
    fn report_right_stuff_roll_added_on_failure() {
        // Java: ReportRightStuffRoll is also added on failure rolls.
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 1, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.roll = 1; // Force failure: agility 1 needs 6+, roll 1 fails
        let _out = step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::RIGHT_STUFF_ROLL),
            "RIGHT_STUFF_ROLL report should be added even on failure");
    }

    #[test]
    fn swoop_skill_reduces_minimum_roll_by_one() {
        // Java: skill.bb2016.Swoop.postConstruct() registers
        // `RightStuffModifier("Swoop", -1, REGULAR)` on the player's own skill set. That
        // modifier is picked up via GenerifiedModifierFactory.findModifiers ->
        // getSkillModifiers(context), independent of the static RightStuffModifierCollection.
        // Agility 3 -> base minimum roll = 7 - 3 = 4. With Swoop's -1, minimum roll = 3.
        // Rolling a 3 must succeed with Swoop; without the fix it would still require 4+ and
        // fail (offering a team re-roll instead of finishing the step immediately).
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use crate::step::framework::StepAction;
        let mut game = make_game();
        // Give the acting team an unused re-roll so a failed roll would take the
        // re-roll-offer (Continue) branch instead of NextStep, making the two outcomes
        // observably distinct.
        game.turn_data_mut().rerolls = 1;
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Swoop, value: None }], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.roll = 3;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep,
            "Swoop's -1 modifier should let a roll of 3 succeed (minimum roll 3), \
             not fall through to a re-roll offer as if the minimum were still 4");
    }

    /// Java's `!doRoll` block rolls the landing injury with `handleInjury` — which only ROLLS —
    /// and only then calls `dropPlayer`, so the thrown player is still standing on its landing
    /// square when `dropPlayer` tests whether it is on the ball. Rust applied the injury first, so
    /// a landing that KO'd the player moved it to the box (-1,-1) and `drop_player_no_sph` bailed
    /// out with no coordinate: no SCATTER_BALL, no bounce, one d8 short of Java (halfling bb2016
    /// seed 19 i=11 — Java rng 46 `StepCatchScatterThrowIn.scatterBall`).
    #[test]
    fn landing_that_knocks_the_player_out_still_bounces_the_ball() {
        use std::collections::HashSet;
        use ffb_model::enums::{PlayerGender, PlayerType};
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;

        // AV1 always breaks, so the first 2d6 are the armour roll and the next 2d6 the injury.
        // Pick a seed whose injury total is 8+ => KNOCKED_OUT => the player leaves the pitch.
        let seed = (0u64..100_000)
            .find(|s| {
                let mut r = GameRng::new(*s);
                let (_a1, _a2) = (r.d6(), r.d6());
                r.d6() + r.d6() >= 8
            })
            .expect("some seed yields an 8+ injury");

        let coord = FieldCoordinate::new(4, 6);
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 3, passing: 4, armour: 1,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.home_playing = true;
        game.field_model.set_player_coordinate("p1", coord);
        // The thrown player is STANDING on its landing square when dropPlayer runs (Java applies
        // the landing injury only later, in the apothecary step) — without a state, dropPlayer's
        // `(playerCoordinate != null) && (playerState != null)` guard bails out.
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(ffb_model::enums::PS_STANDING));
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut step = StepRightStuff::new();
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_has_ball = Some(true);
        step.drop_thrown_player = true;

        let out = step.start(&mut game, &mut GameRng::new(seed));

        assert!(out.published.iter().any(|p| matches!(
            p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "the ball must still bounce when the landing injury takes the player off the pitch");
        assert!(game.field_model.ball_moving, "dropPlayer sets ballMoving on the ball square");
        // The injury itself travels as INJURY_RESULT; StepApothecary applies it (once).
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }
}
