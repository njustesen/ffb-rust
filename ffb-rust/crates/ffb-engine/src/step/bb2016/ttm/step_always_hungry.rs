/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.ttm.StepAlwaysHungry`.
///
/// Step in TTM sequence to handle skill ALWAYS_HUNGRY. Rolls 2+ for "always hungry"
/// (eating the thrown player); on failure rolls 2+ "escape". Both rolls re-rollable.
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory), GOTO_LABEL_ON_SUCCESS (mandatory).
/// Consumed param: THROWN_PLAYER_ID.
///
/// Re-roll order: skill re-roll first (auto-use), then TRR offer.
/// Single re_roll_state tracks re-rolled action (ALWAYS_HUNGRY or ESCAPE).
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::enums::{SkillId, PassOutcome, ReRollSource};
use ffb_model::report::report_always_hungry_roll::ReportAlwaysHungryRoll;
use ffb_model::report::report_escape_roll::ReportEscapeRoll;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Java: `StepAlwaysHungry` (bb2016/ttm).
pub struct StepAlwaysHungry {
    /// Java: `fGotoLabelOnFailure` — mandatory init param.
    goto_label_on_failure: String,
    /// Java: `fGotoLabelOnSuccess` — mandatory init param.
    goto_label_on_success: String,
    /// Java: `fThrownPlayerId`
    thrown_player_id: Option<String>,
    /// Java: AbstractStepWithReRoll fields (shared between AH and Escape phases).
    re_roll_state: ReRollState,
    /// Cached always-hungry roll (0 = not yet rolled).
    roll_ah: i32,
    /// Cached escape roll (0 = not yet rolled).
    roll_escape: i32,
}

impl StepAlwaysHungry {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            goto_label_on_success: String::new(),
            thrown_player_id: None,
            re_roll_state: ReRollState::new(),
            roll_ah: 0,
            roll_escape: 0,
        }
    }

    /// FINISH_BACKLOG R2.2b: one AlwaysHungry / EscapeRoll event per report, as the bb2020 and
    /// bb2025 twins emit them; this bb2016 class emitted none. Collected across the skill re-roll
    /// recursion and attached to whichever outcome ends the call.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut events = Vec::new();
        let out = self.execute_step_inner(game, rng, &mut events);
        out.with_events(events)
    }

    fn execute_step_inner(&mut self, game: &mut Game, rng: &mut GameRng,
                          events: &mut Vec<ffb_model::events::GameEvent>) -> StepOutcome {
        // Java: if (thrownPlayer == null) return
        let thrown_player_id = match &self.thrown_player_id {
            Some(id) => id.clone(),
            None => return StepOutcome::next(),
        };
        if game.player(&thrown_player_id).is_none() {
            return StepOutcome::next();
        }

        let acting_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: boolean doAlwaysHungry = UtilCards.hasUnusedSkillWithProperty(actingPlayer, mightEatPlayerToThrow)
        let has_property = game.player(&acting_id)
            .map(|p| p.has_skill_property(NamedProperties::MIGHT_EAT_PLAYER_TO_THROW))
            .unwrap_or(false);
        // `hasUnusedSkillWithProperty(actingPlayer, ...)` judges "unused" against the ACTING
        // PLAYER's per-activation used set — the same set `markSkillUsed` writes below — not the
        // team Player's. Reading one and writing the other splits a single contract in half.
        let skill_unused = !game.acting_player.used_skills.contains(&SkillId::AlwaysHungry);

        let do_always_hungry = has_property && skill_unused;
        // Java: boolean doEscape = hasSkillWithProperty && !doAlwaysHungry
        let mut do_escape = has_property && !do_always_hungry;

        // Java: if (reRolledAction == ALWAYS_HUNGRY) { if (source == null || !useReRoll) doAlwaysHungry = false }
        let already_rerolled_ah = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "ALWAYS_HUNGRY").unwrap_or(false);
        let mut do_always_hungry = do_always_hungry;
        if do_always_hungry && already_rerolled_ah {
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt.as_ref().map(|s| use_reroll(game, s, &acting_id, rng)).unwrap_or(false);
            if !consumed {
                do_always_hungry = false;
                do_escape = true;
            }
        }

        if do_always_hungry {
            game.turn_data_mut().pass_used = true;

            if self.roll_ah == 0 {
                self.roll_ah = rng.d6();
            }
            let successful = DiceInterpreter::is_always_hungry_successful(self.roll_ah);

            let re_rolled = self.re_roll_state.re_rolled_action
                .as_ref().map(|a| a.name == "ALWAYS_HUNGRY").unwrap_or(false)
                && self.re_roll_state.re_roll_source.is_some();
            game.report_list.add(ReportAlwaysHungryRoll::new(
                Some(acting_id.clone()),
                successful,
                self.roll_ah,
                2,
                re_rolled,
                vec![],
            ));
            events.push(ffb_model::events::GameEvent::AlwaysHungry {
                player_id: acting_id.clone(), roll: self.roll_ah, success: successful });

            if successful {
                return StepOutcome::next();
            }

            // Failure: try re-roll
            if !already_rerolled_ah {
                use ffb_model::model::re_rolled_action::ReRolledAction;
                self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("ALWAYS_HUNGRY"));

                let skill_source = find_skill_reroll_source(game, "ALWAYS_HUNGRY");
                if let Some(source) = skill_source {
                    use_reroll(game, &source, &acting_id, rng);
                    self.re_roll_state.re_roll_source = Some(source);
                    self.roll_ah = 0;
                    return self.execute_step_inner(game, rng, events);
                }

                if let Some(prompt) = ask_for_reroll_if_available(game, "ALWAYS_HUNGRY", 2, false) {
                    self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                    self.roll_ah = 0;
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
            do_escape = true;
        }

        if do_escape {
            // Java: `actingPlayer.markSkillUsed(skill)` writes the ACTING PLAYER's used set (what
            // `hasActed()` reads); the Player-level set is written only for skills whose usage type
            // `isTrackOutsideActivation()`. Writing only the Player's set left `acted()` false, so
            // the thrower was not retired inactive (see the bb2025 twin).
            game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
            if SkillId::AlwaysHungry.usage_type().track_outside_activation() {
                if let Some(p) = game.team_home.player_mut(&acting_id)
                    .or_else(|| game.team_away.player_mut(&acting_id))
                {
                    p.used_skills.insert(SkillId::AlwaysHungry);
                }
            }

            // Java: if (reRolledAction == ESCAPE) { if (source == null || !useReRoll(..., thrownPlayer)) {
            //           setNextAction(GOTO_LABEL, fGotoLabelOnFailure); return; } }
            let already_rerolled_escape = self.re_roll_state.re_rolled_action
                .as_ref().map(|a| a.name == "ESCAPE").unwrap_or(false);
            if already_rerolled_escape {
                let source_opt = self.re_roll_state.re_roll_source.clone();
                let consumed = source_opt.as_ref().map(|s| use_reroll(game, s, &thrown_player_id, rng)).unwrap_or(false);
                if !consumed {
                    let label = self.goto_label_on_failure.clone();
                    return StepOutcome::goto(&label);
                }
            }

            if do_escape {
                if self.roll_escape == 0 {
                    self.roll_escape = rng.d6();
                }
                let successful = DiceInterpreter::is_escape_from_always_hungry_successful(self.roll_escape);

                game.report_list.add(ReportEscapeRoll::new(
                    self.thrown_player_id.clone(),
                    successful,
                    self.roll_escape,
                    2,
                    false,
                    vec![],
                ));
                events.push(ffb_model::events::GameEvent::EscapeRoll {
                    player_id: thrown_player_id.clone(), roll: self.roll_escape, success: successful });

                if successful {
                    let label = self.goto_label_on_success.clone();
                    return StepOutcome::goto(&label)
                        .publish(StepParameter::PassResultParam(PassOutcome::Fumble));
                }

                // Failure: try re-roll
                if !already_rerolled_escape {
                    use ffb_model::model::re_rolled_action::ReRolledAction;
                    self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("ESCAPE"));
                    self.re_roll_state.re_roll_source = None;

                    let skill_source = find_skill_reroll_source(game, "ESCAPE");
                    if let Some(source) = skill_source {
                        use_reroll(game, &source, &acting_id, rng);
                        self.re_roll_state.re_roll_source = Some(source);
                        self.roll_escape = 0;
                        return self.execute_step_inner(game, rng, events);
                    }

                    // Java bb2016 StepAlwaysHungry :168: askForReRollIfAvailable(gameState,
                    // thrownPlayer, ESCAPE, 2, false) -- asked for the THROWN player.
                    if let Some(prompt) = crate::step::util_server_re_roll::ask_for_reroll_if_available_for(
                        game, Some(thrown_player_id.as_str()), "ESCAPE", 2, false) {
                        self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                        self.roll_escape = 0;
                        return StepOutcome::cont().with_prompt(prompt);
                    }
                }

                let label = self.goto_label_on_failure.clone();
                return StepOutcome::goto(&label);
            }
        }

        StepOutcome::next()
    }
}

impl Default for StepAlwaysHungry {
    fn default() -> Self { Self::new() }
}

impl Step for StepAlwaysHungry {
    fn id(&self) -> StepId { StepId::AlwaysHungry }

    /// Java `bb2016.ttm.StepAlwaysHungry.toJsonValue` (:184-190): AbstractStepWithReRoll's keys,
    /// then GOTO_LABEL_ON_FAILURE, GOTO_LABEL_ON_SUCCESS, THROWN_PLAYER_ID. The cached rolls
    /// (`roll_ah`, `roll_escape`) are Rust-only and not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.goto_label_on_success));
        obj.insert("thrownPlayerId".into(), self.thrown_player_id.as_deref().into());
    }

    /// Java `initFrom` (:193-200), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.thrown_player_id = j.opt_str("thrownPlayerId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => self.execute_step(game, rng),
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(s) => { self.goto_label_on_failure = s.clone(); true }
            StepParameter::GotoLabelOnSuccess(s) => { self.goto_label_on_success = s.clone(); true }
            StepParameter::ThrownPlayerId(v)     => { self.thrown_player_id = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use std::collections::HashSet;

    /// Java bb2016 StepAlwaysHungry.toJsonValue :184-190 (after AbstractStepWithReRoll's keys),
    /// initFrom :193-200.
    #[test]
    fn json_round_trip() {
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "END_THROW_TEAM_MATE".into();
        step.goto_label_on_success = "END_SCATTER_PLAYER".into();
        step.thrown_player_id = Some("t".into());
        step.re_roll_state.re_rolled_action = Some(ffb_model::model::re_rolled_action::ReRolledAction::new("ALWAYS_HUNGRY"));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert!(obj.contains_key("reRolledAction"));
        assert_eq!(obj["gotoLabelOnFailure"], serde_json::json!("endThrowTeamMate"));
        assert_eq!(obj["gotoLabelOnSuccess"], serde_json::json!("endScatterPlayer"));
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        let mut back = StepAlwaysHungry::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.re_roll_state.re_rolled_action.as_ref().map(|a| a.name.as_str()), Some("ALWAYS_HUNGRY"));
        assert_eq!(back.goto_label_on_failure, "END_THROW_TEAM_MATE");
        assert_eq!(back.goto_label_on_success, "END_SCATTER_PLAYER");
        assert_eq!(back.thrown_player_id.as_deref(), Some("t"));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player_no_skill(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    fn add_always_hungry_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 2, position_id: "ogre".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 5, agility: 2, passing: 5, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::AlwaysHungry, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.player_id = Some(id.into());
    }

    fn add_thrown_player(game: &mut Game, id: &str) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 3, position_id: "goblin".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 2, agility: 4, passing: 4, armour: 7,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    #[test]
    fn no_thrown_player_returns_next() {
        let mut game = make_game();
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn missing_thrown_player_in_game_returns_next() {
        let mut game = make_game();
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("ghost".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn set_parameter_thrown_player_id() {
        let mut step = StepAlwaysHungry::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_goto_labels() {
        let mut step = StepAlwaysHungry::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("fail".into())));
        assert!(step.set_parameter(&StepParameter::GotoLabelOnSuccess("ok".into())));
        assert_eq!(step.goto_label_on_failure, "fail");
        assert_eq!(step.goto_label_on_success, "ok");
    }

    #[test]
    fn no_always_hungry_skill_returns_next() {
        let mut game = make_game();
        add_player_no_skill(&mut game, "thrower");
        add_thrown_player(&mut game, "target");
        game.acting_player.player_id = Some("thrower".into());
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("target".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    #[test]
    fn always_hungry_roll_success_sets_pass_used_and_returns_next() {
        // seed that produces roll >= 2 for always-hungry check
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        // Find a seed where d6 >= 2 for always-hungry (most seeds)
        let out = step.start(&mut game, &mut GameRng::new(5));
        // Either NEXT_STEP (ah success) or GotoLabel (escape path)
        // Either way, pass_used should be set
        assert!(game.turn_data_home.pass_used);
        let _ = out; // result depends on dice
    }

    #[test]
    fn skill_already_used_goes_to_escape_path() {
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        // mark AlwaysHungry as already used
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Escape path → goes to a label (either success or failure)
        assert!(matches!(out.action, StepAction::GotoLabel));
    }

    #[test]
    fn escape_success_publishes_pass_result_fumble() {
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        // Find a seed where escape roll succeeds (>= 2)
        // Try multiple seeds to find one that succeeds
        for seed in 1..20u64 {
            let mut g2 = game.clone();
            let mut s2 = StepAlwaysHungry::new();
            s2.goto_label_on_failure = "fail".into();
            s2.goto_label_on_success = "success".into();
            s2.thrown_player_id = Some("gob".into());
            let out = s2.start(&mut g2, &mut GameRng::new(seed));
            if out.goto_label.as_deref() == Some("success") {
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Fumble))));
                return;
            }
        }
        panic!("No seed produced escape success in first 20 seeds");
    }

    #[test]
    fn declined_escape_reroll_goes_to_failure_label() {
        // Java: if (ReRolledActions.ESCAPE == getReRolledAction()) {
        //         if ((getReRollSource() == null) || !useReRoll(..., thrownPlayer)) {
        //           setNextAction(GOTO_LABEL, fGotoLabelOnFailure); return; } }
        // A declined re-roll (source == null on retry) must GOTO the failure label,
        // not silently fall through to NEXT_STEP.
        use ffb_model::model::re_rolled_action::ReRolledAction;
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("ESCAPE"));
        step.re_roll_state.re_roll_source = None; // simulates the player declining the re-roll offer
        let out = step.execute_step(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::GotoLabel));
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepAlwaysHungry::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn always_hungry_roll_adds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        step.start(&mut game, &mut GameRng::new(5));
        assert!(game.report_list.has_report(ReportId::ALWAYS_HUNGRY_ROLL));
    }

    #[test]
    fn escape_roll_adds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_always_hungry_player(&mut game, "ogre");
        game.acting_player.used_skills.insert(SkillId::AlwaysHungry);
        add_thrown_player(&mut game, "gob");
        let mut step = StepAlwaysHungry::new();
        step.goto_label_on_failure = "fail".into();
        step.goto_label_on_success = "success".into();
        step.thrown_player_id = Some("gob".into());
        step.start(&mut game, &mut GameRng::new(5));
        assert!(game.report_list.has_report(ReportId::ESCAPE_ROLL));
    }

    /// FINISH_BACKLOG R2.2b: one event per AlwaysHungry / Escape report (bb2016 emitted none).
    #[test]
    fn each_roll_report_has_its_event() {
        use ffb_model::report::report_id::ReportId;
        for seed in 0..12u64 {
            let mut game = make_game();
            add_always_hungry_player(&mut game, "ogre");
            add_thrown_player(&mut game, "gob");
            let mut step = StepAlwaysHungry::new();
            step.goto_label_on_failure = "fail".into();
            step.goto_label_on_success = "success".into();
            step.thrown_player_id = Some("gob".into());
            let out = step.start(&mut game, &mut GameRng::new(seed));
            let count = |id: ReportId| game.report_list.get_reports().iter().filter(|r| r.get_id() == id).count();
            let ah = out.events.iter().filter(|e| matches!(e, ffb_model::events::GameEvent::AlwaysHungry { .. })).count();
            let esc = out.events.iter().filter(|e| matches!(e, ffb_model::events::GameEvent::EscapeRoll { .. })).count();
            assert_eq!(ah, count(ReportId::ALWAYS_HUNGRY_ROLL), "seed {seed}");
            assert_eq!(esc, count(ReportId::ESCAPE_ROLL), "seed {seed}");
        }
    }
}
