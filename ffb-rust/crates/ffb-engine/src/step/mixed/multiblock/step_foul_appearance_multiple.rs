/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.multiblock.StepFoulAppearanceMultiple`.
///
/// Rolls Foul Appearance for all current block targets (BB2020 + BB2025).
/// The roll is FoulAppearanceBehaviour's AbstractStepModifierMultipleBlock (`FoulAppearanceMultipleStepModifier`).
///
/// For each target with `forceRollBeforeBeingBlocked`:
///   - Roll D6; success (>=2) → attacker may block them (removed from blockTargets)
///   - Failure → `PLAYER_ID_TO_REMOVE` published (target removed from block list)
///   - If all targets failed and goToLabelOnFailure is set → GOTO failure label
///
/// Client command `CLIENT_USE_RE_ROLL_FOR_TARGET(FOUL_APPEARANCE)` triggers a re-roll;
/// `CLIENT_PLAYER_CHOICE(LORD_OF_CHAOS)` chooses the single-use re-roll player.
use std::collections::HashMap;
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::mixed::multiblock::abstract_step_multiple::AbstractStepMultiple;

/// Java: `StepFoulAppearanceMultiple` (mixed/multiblock, BB2020 + BB2025).
///
/// Logic inlined from `AbstractStepModifierMultipleBlock<StepFoulAppearanceMultiple>` in
/// `FoulAppearanceBehaviour`.
pub struct StepFoulAppearanceMultiple {
    /// Java: `state.goToLabelOnFailure` (mandatory init param GOTO_LABEL_ON_FAILURE)
    pub goto_label_on_failure: String,
    /// Java: `state.blockTargets` — mutable during rolling (successes removed)
    pub block_targets: Vec<String>,
    /// Java: `state.initialCount` — count before rolling (after requiresRoll filter)
    initial_count: usize,
    /// Java: `state.firstRun`
    first_run: bool,
    /// Java: `state.reRollTarget`
    pub re_roll_target: Option<String>,
    /// Java: `state.reRollSource`
    re_roll_source: Option<ReRollSource>,
    /// Java: `state.reRollAvailableAgainst`
    re_roll_available_against: Vec<String>,
    /// Java: `state.minimumRolls`
    minimum_rolls: HashMap<String, i32>,
    /// Java: base `AbstractStepMultiple` / `SingleReRollUseState`
    base: AbstractStepMultiple,
}

impl StepFoulAppearanceMultiple {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            goto_label_on_failure: goto_label_on_failure.into(),
            block_targets: Vec::new(),
            initial_count: 0,
            first_run: true,
            re_roll_target: None,
            re_roll_source: None,
            re_roll_available_against: Vec::new(),
            minimum_rolls: HashMap::new(),
            base: AbstractStepMultiple::new(),
        }
    }

    /// Java: `getGameState().executeStepHooks(this, state)` -- the skill's
    /// AbstractStepModifierMultipleBlock (`skill_behaviour/mixed/abstract_step_modifier_multiple_block.rs`).
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        use crate::skill_behaviour::mixed::abstract_step_modifier_multiple_block::MultipleRollsHookState;
        let mut hs = MultipleRollsHookState {
            goto_label_on_failure: std::mem::take(&mut self.goto_label_on_failure),
            block_targets: std::mem::take(&mut self.block_targets),
            initial_count: self.initial_count,
            first_run: self.first_run,
            re_roll_target: self.re_roll_target.take(),
            re_roll_source: self.re_roll_source.take(),
            re_roll_available_against: std::mem::take(&mut self.re_roll_available_against),
            minimum_rolls: std::mem::take(&mut self.minimum_rolls),
            outcome: None,
        };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::FoulAppearanceMultiple, &mut hs);
        self.block_targets = hs.block_targets;
        self.initial_count = hs.initial_count;
        self.first_run = hs.first_run;
        self.re_roll_target = hs.re_roll_target;
        self.re_roll_source = hs.re_roll_source;
        self.re_roll_available_against = hs.re_roll_available_against;
        self.minimum_rolls = hs.minimum_rolls;
        self.goto_label_on_failure = hs.goto_label_on_failure;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

/// Java `StepStateMultipleRolls.toJsonValue` (bb2020/StepStateMultipleRolls.java:32-48), key
/// order as Java. `teamReRollAvailable`, `proReRollAvailable`, `consummateAvailable` and
/// `singleUseReRollSource` have no Rust state (Rust computes them locally in
/// `build_reroll_prompt` when it shows the dialog), so Java's defaults false / null are written.
#[allow(clippy::too_many_arguments)]
fn step_state_json(
    goto_label_on_failure: &str,
    block_targets: &[String],
    re_roll_target: Option<&str>,
    first_run: bool,
    re_roll_available_against: &[String],
    re_roll_source: Option<&ReRollSource>,
    minimum_rolls: &HashMap<String, i32>,
    initial_count: usize,
    player_id_single_use_re_roll: Option<&str>,
) -> serde_json::Value {
    use crate::step::step_json;
    let mut s = serde_json::Map::new();
    s.insert("gotoLabelOnFailure".into(), step_json::label(goto_label_on_failure));
    s.insert("playerIds".into(), step_json::strings(Some(block_targets)));
    s.insert("playerId".into(), re_roll_target.into());
    s.insert("firstRun".into(), first_run.into());
    s.insert("proReRollOption".into(), false.into());
    s.insert("teamReRollOption".into(), false.into());
    s.insert("consummateOption".into(), false.into());
    s.insert("reRollAvailableFor".into(), step_json::strings(Some(re_roll_available_against)));
    s.insert("reRollSource".into(), re_roll_source
        .map(|r| ffb_model::model::re_roll_sources::java_name(&r.name).unwrap_or(r.name.as_str()).to_string()).into());
    s.insert("minimumRolls".into(), serde_json::Value::Object(
        minimum_rolls.iter().map(|(k, v)| (k.clone(), serde_json::Value::from(*v))).collect()));
    s.insert("number".into(), (initial_count as i32).into());
    s.insert("reRollSourceSingleUse".into(), serde_json::Value::Null);
    s.insert("playerIdSingleUseReRoll".into(), player_id_single_use_re_roll.into());
    serde_json::Value::Object(s)
}

/// Java `JsonIntegerMapOption.getFrom` for MINIMUM_ROLLS (an object of player id -> int).
fn minimum_rolls_from(s: &serde_json::Map<String, serde_json::Value>) -> HashMap<String, i32> {
    s.get("minimumRolls").and_then(|v| v.as_object())
        .map(|m| m.iter().filter_map(|(k, v)| v.as_i64().map(|i| (k.clone(), i as i32))).collect())
        .unwrap_or_default()
}

impl Default for StepFoulAppearanceMultiple {
    fn default() -> Self { Self::new("") }
}

impl Step for StepFoulAppearanceMultiple {
    fn id(&self) -> StepId { StepId::FoulAppearanceMultiple }

    /// Java `toJsonValue` (StepFoulAppearanceMultiple.java:111-115): STEP_STATE, the
    /// `StepStateMultipleRolls.toJsonValue` object (bb2020/StepStateMultipleRolls.java:32-48).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("stepState".into(), step_state_json(
            &self.goto_label_on_failure, &self.block_targets, self.re_roll_target.as_deref(), self.first_run,
            &self.re_roll_available_against, self.re_roll_source.as_ref(), &self.minimum_rolls,
            self.initial_count, self.base.state.id.as_deref()));
    }

    /// Java `initFrom` (StepFoulAppearanceMultiple.java:118-123): STEP_STATE read by
    /// `StepStateMultipleRolls.initFrom` (:51-67).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let empty = serde_json::Map::new();
        let s = obj.get("stepState").and_then(|v| v.as_object()).unwrap_or(&empty);
        let j = crate::step::step_json::JsonIn(s);
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.block_targets = j.strings("playerIds").unwrap_or_default();
        self.re_roll_target = j.opt_str("playerId");
        self.first_run = j.bool("firstRun");
        self.re_roll_available_against = j.strings("reRollAvailableFor").unwrap_or_default();
        self.re_roll_source = j.opt_str("reRollSource")
            .map(|n| ReRollSource::new(ffb_model::model::re_roll_sources::engine_name(&n)));
        self.minimum_rolls = minimum_rolls_from(s);
        self.initial_count = j.i32("number").max(0) as usize;
        self.base.state.id = j.opt_str("playerIdSingleUseReRoll");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRollForTarget { re_rolled_action, re_roll_source, target_id }
                if re_rolled_action.as_deref() == Some("FOUL_APPEARANCE") =>
            {
                self.re_roll_target = target_id.clone();
                // Java: AbstractStepMultiple.reRollSourceSuccessfully(command.getReRollSource())
                let proceed = crate::step::mixed::multiblock::abstract_step_multiple::re_roll_source_successfully(
                    &mut self.base.state,
                    re_roll_source.as_deref().unwrap_or(""),
                    game,
                );
                if proceed {
                    self.re_roll_source = re_roll_source.as_ref().map(|s| ReRollSource::new(s));
                    return self.execute_step(game, rng);
                }
                StepOutcome::cont()
            }
            Action::LordOfChaosChoice { player_id } => {
                self.base.apply_lord_of_chaos_command(game, player_id.as_deref());
                self.execute_step(game, rng)
            }
            _ => StepOutcome::next(),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => {
                self.goto_label_on_failure = v.clone();
                true
            }
            StepParameter::BlockTargets(ids) => {
                self.block_targets.extend(ids.iter().filter_map(|t| t.get_player_id().cloned()));
                true
            }
            StepParameter::PlayerIdToRemove(id) => {
                self.block_targets.retain(|t| t != id);
                true
            }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PlayerState as PS, PS_STANDING, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use std::collections::HashSet;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, skills: Vec<SkillId>) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(player); }
        else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PS::new(PS_STANDING));
    }

    #[test]
    fn no_attacker_returns_next_step() {
        let mut step = StepFoulAppearanceMultiple::new("fail");
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn goto_label_set_from_parameter() {
        let mut step = StepFoulAppearanceMultiple::default();
        step.set_parameter(&StepParameter::GotoLabelOnFailure("skip_block".into()));
        assert_eq!(step.goto_label_on_failure, "skip_block");
    }

    #[test]
    fn block_targets_added_via_parameter() {
        let mut step = StepFoulAppearanceMultiple::default();
        step.set_parameter(&StepParameter::BlockTargets(vec!["t1".into(), "t2".into()]));
        assert_eq!(step.block_targets, vec!["t1", "t2"]);
    }

    #[test]
    fn player_id_to_remove_shrinks_targets() {
        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into(), "p2".into()]));
        step.set_parameter(&StepParameter::PlayerIdToRemove("p1".into()));
        assert_eq!(step.block_targets, vec!["p2"]);
    }

    #[test]
    fn no_fa_targets_returns_next_step() {
        // Attacker vs defender with no FA — requiresRoll false for all → NEXT_STEP
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn fa_target_success_removes_from_block_targets() {
        // Defender has FoulAppearance. Roll of 6 → success → removed from blockTargets.
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        // Seed that produces a high roll (success >=2)
        let out = step.start(&mut game, &mut GameRng::new(1));
        // Success: block_targets now empty → NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.block_targets.is_empty());
    }

    #[test]
    fn all_fa_targets_fail_with_goto_label_returns_goto() {
        // 1 defender with FA, 1 total initial target. Roll of 1 → fail → all failed → GOTO.
        // Use seed 0 which consistently produces 1 on first roll.
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def1", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        // Pre-set initial_count to match the single FA defender
        let mut step = StepFoulAppearanceMultiple::new("goto_fail");
        step.block_targets = vec!["def1".into()];
        step.first_run = false; // skip first-run filtering
        step.initial_count = 1;
        step.re_roll_available_against = vec!["def1".into()];
        // Simulate: still 1 target remaining (failed roll)
        // handle_remaining directly
        let out = step.start(&mut game, &mut GameRng::new(0)); // a declined re-roll: Java nextStep
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn unhandled_targets_publishes_player_id_to_remove() {
        // 2 initial targets, 1 has FA and fails, 1 doesn't have FA
        // After filtering: 1 in block_targets. After fail: 1 remains.
        // initial_count was 2 (before filtering), block_targets.len() = 1 → not equal → unhandled callback
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def_no_fa", FieldCoordinate::new(5, 6), vec![]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(6, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("goto_fail");
        // initial_count = 2 (def_no_fa + def_fa), after filtering block_targets = [def_fa]
        // After FA roll fails: block_targets = [def_fa], initial_count = 2
        // block_targets.len() (1) != initial_count (2) → unhandledTargetsCallback
        step.block_targets = vec!["def_fa".into()];
        step.first_run = false;
        step.initial_count = 2; // 2 total originally
        let out = step.start(&mut game, &mut GameRng::new(0)); // a declined re-roll: Java nextStep
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PlayerIdToRemove(id) if id == "def_fa")));
    }

    #[test]
    fn attacker_with_fa_cancel_returns_next_step() {
        // Attacker has a skill cancelling forceRollBeforeBeingBlocked → canBeSkipped → NEXT_STEP
        let mut game = make_game();
        game.home_playing = true;
        // Juggernaut cancels forceRollBeforeBeingBlocked (via cancelsForceRollBeforeBeingBlocked)
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![SkillId::Juggernaut]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["def_fa".into()]));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn empty_block_targets_returns_next_step() {
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        // No block targets set
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_unrecognised_returns_next() {
        let mut step = StepFoulAppearanceMultiple::new("fail");
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn failed_roll_with_team_reroll_available_offers_dialog() {
        let seed = seed_for_d6(1); // min_roll=2, roll 1 fails
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["def_fa".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "team re-roll available → offer dialog");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollForTargets { .. })));
    }

    #[test]
    fn failed_roll_with_no_reroll_source_falls_through_to_goto() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["def_fa".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        // No reroll source → falls straight through to nextStep's goto-on-total-failure
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(out.prompt.is_none());
    }

    #[test]
    fn full_reroll_round_trip_via_action_use_reroll_for_target() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["def_fa".into()]));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);

        let out2 = step.handle_command(
            &Action::UseReRollForTarget {
                re_rolled_action: Some("FOUL_APPEARANCE".into()),
                re_roll_source: Some("TRR".into()),
                target_id: Some("def_fa".into()),
            },
            &mut game,
            &mut GameRng::new(seed_for_d6(4)),
        );
        assert_eq!(out2.action, StepAction::NextStep);
        assert!(step.block_targets.is_empty());
        assert_eq!(game.turn_data_home.rerolls, 0, "TRR token consumed");
    }

    /// Java AbstractStepModifierMultipleBlock: a decline (no target / no source) goes to
    /// nextStep — the all-failed GOTO here — instead of re-raising the dialog; each roll is
    /// reported as a foulAppearanceRoll naming its target.
    #[test]
    fn declined_reroll_dialog_resolves_and_rolls_are_reported() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), vec![]);
        add_player(&mut game, false, "def_fa", FieldCoordinate::new(5, 6), vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepFoulAppearanceMultiple::new("fail");
        step.set_parameter(&StepParameter::BlockTargets(vec!["def_fa".into()]));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        use ffb_model::report::report_id::ReportId;
        assert!(game.report_list.has_report(ReportId::FOUL_APPEARANCE_ROLL));

        let out2 = step.handle_command(
            &Action::UseReRollForTarget { re_rolled_action: Some("FOUL_APPEARANCE".into()), re_roll_source: None, target_id: None },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out2.action, StepAction::GotoLabel);
        assert!(out2.prompt.is_none());
        assert_eq!(game.turn_data_home.rerolls, 1, "declined: no TRR spent");
    }

    #[test]
    fn json_round_trip_step_state() {
        // Java StepFoulAppearanceMultiple.toJsonValue :113 -> StepStateMultipleRolls.toJsonValue :34-46.
        let mut step = StepFoulAppearanceMultiple::new("END_SELECTING");
        step.block_targets = vec!["d1".into()];
        step.re_roll_target = Some("d1".into());
        step.first_run = false;
        step.re_roll_available_against = vec!["d1".into()];
        step.re_roll_source = Some(ReRollSource::new("TRR"));
        step.minimum_rolls.insert("d1".into(), 2);
        step.initial_count = 1;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let s = obj["stepState"].as_object().unwrap();
        assert_eq!(s["gotoLabelOnFailure"], serde_json::json!("endSelecting"));
        assert_eq!(s["playerIds"], serde_json::json!(["d1"]));
        assert_eq!(s["playerId"], serde_json::json!("d1"));
        assert_eq!(s["firstRun"], serde_json::json!(false));
        assert_eq!(s["teamReRollOption"], serde_json::json!(false));
        assert_eq!(s["reRollAvailableFor"], serde_json::json!(["d1"]));
        assert_eq!(s["reRollSource"], serde_json::json!("Team ReRoll"));
        assert_eq!(s["minimumRolls"], serde_json::json!({"d1": 2}));
        assert_eq!(s["number"], serde_json::json!(1));
        assert!(s["playerIdSingleUseReRoll"].is_null());
        // Java initFrom :121 -> StepStateMultipleRolls.initFrom :53-65.
        let mut back = StepFoulAppearanceMultiple::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_failure, "END_SELECTING");
        assert_eq!(back.block_targets, vec!["d1"]);
        assert_eq!(back.re_roll_target.as_deref(), Some("d1"));
        assert!(!back.first_run);
        assert_eq!(back.re_roll_available_against, vec!["d1"]);
        assert_eq!(back.re_roll_source.as_ref().map(|r| r.name.as_str()), Some("TRR"));
        assert_eq!(back.minimum_rolls.get("d1"), Some(&2));
        assert_eq!(back.initial_count, 1);
    }
}
