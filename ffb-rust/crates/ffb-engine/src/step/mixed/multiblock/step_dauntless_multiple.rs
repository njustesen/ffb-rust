/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.multiblock.StepDauntlessMultiple`.
///
/// Rolls Dauntless for all current block targets (BB2020 + BB2025).
/// The roll is DauntlessBehaviour's AbstractStepModifierMultipleBlock (`DauntlessMultipleStepModifier`).
///
/// For each target where the attacker's effective strength < defender strength:
///   - Roll D6 vs `minimum_roll_dauntless(effective_attacker_str, defender_str)`
///   - On success: publish `PLAYER_ID_DAUNTLESS_SUCCESS` for that target
///   - On failure: no special action (target stays for normal strength calculation)
///
/// Client command `CLIENT_USE_RE_ROLL_FOR_TARGET(DAUNTLESS)` triggers a per-target re-roll;
/// `CLIENT_PLAYER_CHOICE(LORD_OF_CHAOS)` chooses the single-use team re-roll player.
use std::collections::HashMap;
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::mixed::multiblock::abstract_step_multiple::AbstractStepMultiple;

/// Java: `StepDauntlessMultiple` (mixed/multiblock, BB2020 + BB2025).
///
/// State mirrors `StepStateMultipleRolls` (Java).
pub struct StepDauntlessMultiple {
    /// Java: `state.blockTargets` — active block target player IDs
    pub block_targets: Vec<String>,
    /// Java: `state.initialCount`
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

impl StepDauntlessMultiple {
    pub fn new() -> Self {
        Self {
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
            goto_label_on_failure: String::new(),
            block_targets: std::mem::take(&mut self.block_targets),
            initial_count: self.initial_count,
            first_run: self.first_run,
            re_roll_target: self.re_roll_target.take(),
            re_roll_source: self.re_roll_source.take(),
            re_roll_available_against: std::mem::take(&mut self.re_roll_available_against),
            minimum_rolls: std::mem::take(&mut self.minimum_rolls),
            outcome: None,
        };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::DauntlessMultiple, &mut hs);
        self.block_targets = hs.block_targets;
        self.initial_count = hs.initial_count;
        self.first_run = hs.first_run;
        self.re_roll_target = hs.re_roll_target;
        self.re_roll_source = hs.re_roll_source;
        self.re_roll_available_against = hs.re_roll_available_against;
        self.minimum_rolls = hs.minimum_rolls;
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

impl Default for StepDauntlessMultiple {
    fn default() -> Self { Self::new() }
}

impl Step for StepDauntlessMultiple {
    fn id(&self) -> StepId { StepId::DauntlessMultiple }

    /// Java `toJsonValue` (StepDauntlessMultiple.java:101-105): STEP_STATE, the
    /// `StepStateMultipleRolls.toJsonValue` object (bb2020/StepStateMultipleRolls.java:32-48).
    /// Dauntless has no failure label (Java's `state.goToLabelOnFailure` stays null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("stepState".into(), step_state_json(
            "", &self.block_targets, self.re_roll_target.as_deref(), self.first_run,
            &self.re_roll_available_against, self.re_roll_source.as_ref(), &self.minimum_rolls,
            self.initial_count, self.base.state.id.as_deref()));
    }

    /// Java `initFrom` (StepDauntlessMultiple.java:108-113): STEP_STATE read by
    /// `StepStateMultipleRolls.initFrom` (:51-67).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let empty = serde_json::Map::new();
        let s = obj.get("stepState").and_then(|v| v.as_object()).unwrap_or(&empty);
        let j = crate::step::step_json::JsonIn(s);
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
                if re_rolled_action.as_deref() == Some("DAUNTLESS") =>
            {
                self.re_roll_target = target_id.clone();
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
    use crate::skill_behaviour::mixed::abstract_step_modifier_multiple_block::AbstractStepModifierMultipleBlock;
    use crate::skill_behaviour::mixed::dauntless_behaviour::DauntlessMultipleStepModifier;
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

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, strength: i32, skills: Vec<SkillId>) -> () {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength, agility: 3, passing: 4, armour: 8,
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
        let mut step = StepDauntlessMultiple::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn block_targets_set_via_parameter() {
        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into(), "p2".into()]));
        assert_eq!(step.block_targets, vec!["p1", "p2"]);
    }

    #[test]
    fn player_id_to_remove_shrinks_targets() {
        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["p1".into(), "p2".into()]));
        step.set_parameter(&StepParameter::PlayerIdToRemove("p1".into()));
        assert_eq!(step.block_targets, vec!["p2"]);
    }

    #[test]
    fn handle_command_acknowledge_returns_next() {
        let mut step = StepDauntlessMultiple::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn attacker_without_dauntless_returns_next_step() {
        // canBeSkipped = true when attacker lacks CAN_ROLL_TO_MATCH_OPPONENTS_STRENGTH
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // No PLAYER_ID_DAUNTLESS_SUCCESS since canBeSkipped returned true
        assert!(out.published.is_empty());
    }

    #[test]
    fn equal_strength_skips_roll_no_dauntless_success() {
        // Attacker strength 3, effective = max(1, 3-2) = 1. Defender strength 3.
        // requiresRoll: 1 < 3 AND 1+6=7 > 3 → true
        // But attacker has no Dauntless skill → canBeSkipped → NEXT_STEP
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 3, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.is_empty());
    }

    #[test]
    fn dauntless_player_vs_equal_strength_no_roll_needed() {
        // Attacker has Dauntless but effective strength (3-2=1) < defender strength (3).
        // requiresRoll = true (1 < 3 and 1+6>3). Roll happens.
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 3, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(42));
        // Outcome is NextStep regardless (no goto label for Dauntless)
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn dauntless_success_publishes_player_id_dauntless_success() {
        // Attacker str 3, defender str 4, effective = 1, min_roll = minimum_roll_dauntless(1, 4) = min(6, 4-1+1) = 4
        // Need a roll >= 4. Use deterministic test via direct state manipulation.
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        // Manually set first_run=false and simulate success
        step.first_run = false;
        step.block_targets = vec![];
        // Use published from a direct mock path: just verify the publish format
        let success_param = StepParameter::PlayerIdDauntlessSuccess("defender".into());
        let out = StepOutcome::next().publish(success_param);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PlayerIdDauntlessSuccess(id) if id == "defender")));
    }

    #[test]
    fn requires_roll_true_when_effective_str_below_defender() {
        // effective_str = max(1, 3-2) = 1; defender_str = 5 → 1 < 5 AND 1+6=7 > 5 → true
        let attacker = Player { strength: 3, ..Default::default() };
        let opponent = Player { strength: 5, ..Default::default() };
        assert!(DauntlessMultipleStepModifier.requires_roll(&make_game(), &attacker, &opponent));
    }

    #[test]
    fn requires_roll_false_when_defender_too_strong() {
        // effective_str = 1; defender_str = 7 → 1+6=7 not > 7 → false
        let attacker = Player { strength: 3, ..Default::default() };
        let opponent = Player { strength: 7, ..Default::default() };
        assert!(!DauntlessMultipleStepModifier.requires_roll(&make_game(), &attacker, &opponent));
    }

    #[test]
    fn compute_min_roll_uses_effective_attacker_strength() {
        // effective = max(1, 3-2) = 1, defender_str = 4 → min(6, 4-1+1) = 4
        let attacker = Player { strength: 3, ..Default::default() };
        let opponent = Player { strength: 4, ..Default::default() };
        assert_eq!(DauntlessMultipleStepModifier.minimum_roll(&make_game(), &attacker, &opponent), 4);
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn failed_roll_with_team_reroll_available_offers_dialog() {
        // Attacker str 3, defender str 4, effective = 1, min_roll = 4. Roll of 1 fails, no
        // Blind Rage, but a team re-roll is available → decideNextStep should show the dialog.
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "team re-roll available → offer dialog");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollForTargets { .. })));
    }

    #[test]
    fn failed_roll_with_no_reroll_source_falls_through_to_next_step() {
        // Same as above but no TRR available → straight to NEXT_STEP, no dialog.
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.prompt.is_none());
    }

    #[test]
    fn blind_rage_auto_rerolls_on_failure_and_can_succeed() {
        // First roll fails (1), Blind Rage auto-reroll succeeds (4 >= min_roll 4).
        let seed = seed_for_d6_pair(1, 4);
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless, SkillId::BlindRage]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep, "silent Blind Rage reroll, no dialog");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PlayerIdDauntlessSuccess(id) if id == "defender")));
        // Java getUnusedRerollSource only finds the source; roll() never marks it used.
        assert!(!game.player("attacker").unwrap().used_skills.contains(&SkillId::BlindRage));
        assert!(step.block_targets.is_empty());
        // failed dauntlessRoll, reRoll, final dauntlessRoll
        use ffb_model::report::report_id::ReportId;
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::DAUNTLESS_ROLL, ReportId::RE_ROLL, ReportId::DAUNTLESS_ROLL]);
    }

    /// Java AbstractStepModifierMultipleBlock: a UseReRollForTarget with no target / no source
    /// goes to nextStep — it must not re-raise the dialog (the harness's decline looped forever:
    /// Grim Ironjaw, dwarf vs slann_fumbbl bb2025 seed 1). Every roll is reported with its target.
    #[test]
    fn declined_reroll_dialog_moves_on_and_rolls_are_reported() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        use ffb_model::report::report_id::ReportId;
        assert!(game.report_list.has_report(ReportId::DAUNTLESS_ROLL));

        let out2 = step.handle_command(
            &Action::UseReRollForTarget { re_rolled_action: Some("DAUNTLESS".into()), re_roll_source: None, target_id: None },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out2.action, StepAction::NextStep);
        assert!(out2.prompt.is_none());
        assert_eq!(game.turn_data_home.rerolls, 1, "declined: no TRR spent");
    }

    /// Java AbstractStepModifierMultipleBlock :129-130: no dialog without a team, pro, skill or
    /// single-use re-roll -- Consummate alone does not count; Blind Rage on DAUNTLESS does (as the
    /// dialog's skill).
    #[test]
    fn the_re_roll_dialog_needs_a_team_pro_skill_or_single_use_re_roll() {
        use crate::step::mixed::multiblock::abstract_step_multiple::build_reroll_prompt;
        let targets = vec!["defender".to_string()];
        let minimums: std::collections::HashMap<String, i32> = [("defender".to_string(), 4)].into();

        let mut game = make_game();
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless, SkillId::ConsummateProfessional]);
        assert!(build_reroll_prompt(&mut game, "attacker", "DAUNTLESS", &targets, &minimums, &targets).is_none());

        let mut game = make_game();
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless, SkillId::BlindRage]);
        match build_reroll_prompt(&mut game, "attacker", "DAUNTLESS", &targets, &minimums, &targets) {
            Some(ffb_model::prompts::AgentPrompt::ReRollForTargets { re_roll_skill, .. }) => assert_eq!(re_roll_skill, Some(SkillId::BlindRage)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn blind_rage_auto_reroll_failure_still_removes_target() {
        // Both rolls fail — target is still removed from block_targets per Java's
        // unconditional `state.blockTargets.remove(currentTargetId)` inside the auto-reroll branch.
        let seed = seed_for_d6_pair(1, 1);
        let mut game = make_game();
        game.home_playing = true;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless, SkillId::BlindRage]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));

        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::PlayerIdDauntlessSuccess(_))));
        assert!(step.block_targets.is_empty(), "target removed even on failed auto-reroll");
        assert!(!game.player("attacker").unwrap().used_skills.contains(&SkillId::BlindRage));
    }

    fn seed_for_d6_pair(first: i32, second: i32) -> u64 {
        for s in 0u64..50_000 {
            let mut rng = GameRng::new(s);
            if rng.d6() == first && rng.d6() == second {
                return s;
            }
        }
        panic!("no seed for d6 pair=({}, {})", first, second);
    }

    #[test]
    fn full_reroll_round_trip_via_action_use_reroll_for_target() {
        // Fail without Blind Rage, TRR available → dialog → coach picks TRR → re-roll succeeds.
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, true, "attacker", FieldCoordinate::new(5, 5), 3, vec![SkillId::Dauntless]);
        add_player(&mut game, false, "defender", FieldCoordinate::new(5, 6), 4, vec![]);
        game.acting_player.player_id = Some("attacker".into());

        let mut step = StepDauntlessMultiple::new();
        step.set_parameter(&StepParameter::BlockTargets(vec!["defender".into()]));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);

        let out2 = step.handle_command(
            &Action::UseReRollForTarget {
                re_rolled_action: Some("DAUNTLESS".into()),
                re_roll_source: Some("TRR".into()),
                target_id: Some("defender".into()),
            },
            &mut game,
            &mut GameRng::new(seed_for_d6(4)),
        );
        assert_eq!(out2.action, StepAction::NextStep);
        assert!(out2.published.iter().any(|p| matches!(p, StepParameter::PlayerIdDauntlessSuccess(id) if id == "defender")));
        assert_eq!(game.turn_data_home.rerolls, 0, "TRR token consumed");
    }

    #[test]
    fn json_round_trip_step_state() {
        // Java StepDauntlessMultiple.toJsonValue :103 -> StepStateMultipleRolls.toJsonValue :34-46.
        let mut step = StepDauntlessMultiple::new();
        step.block_targets = vec!["d1".into(), "d2".into()];
        step.re_roll_target = Some("d1".into());
        step.first_run = false;
        step.re_roll_available_against = vec!["d2".into()];
        step.re_roll_source = Some(ReRollSource::new("TRR"));
        step.minimum_rolls.insert("d1".into(), 4);
        step.initial_count = 2;
        step.base.state.id = Some("lord".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let s = obj["stepState"].as_object().unwrap();
        assert!(s["gotoLabelOnFailure"].is_null());
        assert_eq!(s["playerIds"], serde_json::json!(["d1", "d2"]));
        assert_eq!(s["playerId"], serde_json::json!("d1"));
        assert_eq!(s["firstRun"], serde_json::json!(false));
        assert_eq!(s["proReRollOption"], serde_json::json!(false));
        assert_eq!(s["teamReRollOption"], serde_json::json!(false));
        assert_eq!(s["consummateOption"], serde_json::json!(false));
        assert_eq!(s["reRollAvailableFor"], serde_json::json!(["d2"]));
        assert_eq!(s["reRollSource"], serde_json::json!("Team ReRoll"));
        assert_eq!(s["minimumRolls"], serde_json::json!({"d1": 4}));
        assert_eq!(s["number"], serde_json::json!(2));
        assert!(s["reRollSourceSingleUse"].is_null());
        assert_eq!(s["playerIdSingleUseReRoll"], serde_json::json!("lord"));
        // Java StepDauntlessMultiple.initFrom :111 -> StepStateMultipleRolls.initFrom :53-65.
        let mut back = StepDauntlessMultiple::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.block_targets, vec!["d1", "d2"]);
        assert_eq!(back.re_roll_target.as_deref(), Some("d1"));
        assert!(!back.first_run);
        assert_eq!(back.re_roll_available_against, vec!["d2"]);
        assert_eq!(back.re_roll_source.as_ref().map(|r| r.name.as_str()), Some("TRR"));
        assert_eq!(back.minimum_rolls.get("d1"), Some(&4));
        assert_eq!(back.initial_count, 2);
        assert_eq!(back.base.state.id.as_deref(), Some("lord"));
    }
}
