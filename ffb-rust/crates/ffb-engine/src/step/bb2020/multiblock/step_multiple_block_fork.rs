use ffb_model::enums::{BlockResult, PlayerState};
use ffb_model::model::block_kind::BlockKind;
use ffb_model::model::block_target::BlockTarget;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{SequenceStep, Step, StepOutcome, StepParameter};
use crate::step::framework::StepId;

/// Java: `parameterToConsume` — BLOCK_ROLL, BLOCK_RESULT, DICE_INDEX, NR_OF_DICE,
/// STARTING_PUSHBACK_SQUARE, DEFENDER_PUSHED, FOLLOWUP_CHOICE, USING_STAB, OLD_DEFENDER_STATE.
/// (The BB2025 class has no USING_STAB: it has no stab in a multiple block.)
fn params_to_consume() -> Vec<std::mem::Discriminant<StepParameter>> {
    vec![
        std::mem::discriminant(&StepParameter::BlockRoll(vec![])),
        std::mem::discriminant(&StepParameter::BlockResult(BlockResult::Pushback)),
        std::mem::discriminant(&StepParameter::DiceIndex(0)),
        std::mem::discriminant(&StepParameter::NrOfDice(0)),
        std::mem::discriminant(&StepParameter::StartingPushbackSquare(None)),
        std::mem::discriminant(&StepParameter::DefenderPushed(false)),
        std::mem::discriminant(&StepParameter::FollowupChoice(false)),
        std::mem::discriminant(&StepParameter::UsingStab(false)),
        std::mem::discriminant(&StepParameter::OldDefenderState(PlayerState::new(0))),
    ]
}

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.multiblock.StepMultipleBlockFork`.
///
/// Initial fork step for multiple block. Differences from the BB2025 class, all load-bearing:
///   - targets are grouped by `BlockKind`; only the BLOCK group drives the main sequence,
///   - the per-target loop has NO `PICK_UP` (that entry is BB2025-only),
///   - the STAB group gets one sequence PER TARGET, in reverse order, ending
///     `STAB -> HANDLE_DROP_PLAYER_CONTEXT -> REPORT_STAB_INJURY -> CONSUME_PARAMETER`, and
///     publishes OLD_DEFENDER_STATE and USING_STAB.
///
/// `REPORT_STAB_INJURY` hangs off that last branch and has no other route into a game
/// (docs/DEAD_STEP_INVENTORY.md).
///
/// init parameters: BLOCK_TARGETS. setParameter: PLAYER_ID_TO_REMOVE (consumed).
pub struct StepMultipleBlockFork {
    /// Java: `targets` — `List<BlockTarget>`, each with its own `BlockKind`.
    pub targets: Vec<BlockTarget>,
}

impl StepMultipleBlockFork {
    pub fn new(targets: Vec<BlockTarget>) -> Self {
        Self { targets }
    }
}

impl Default for StepMultipleBlockFork {
    fn default() -> Self { Self::new(Vec::new()) }
}

impl Step for StepMultipleBlockFork {
    fn id(&self) -> StepId { StepId::MultipleBlockFork }

    /// Java bb2020 `StepMultipleBlockFork.toJsonValue` (:134-140): SELECTED_BLOCK_TARGETS, each
    /// `BlockTarget.toJsonValue`. `parameterToConsume` is a constant set and not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("selectedBlockTargets".into(),
            serde_json::Value::Array(self.targets.iter().map(BlockTarget::to_json_value).collect()));
    }

    /// Java bb2020 `StepMultipleBlockFork.initFrom` (:143-151): each SELECTED_BLOCK_TARGETS
    /// element added to `targets`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        if let Some(a) = obj.get("selectedBlockTargets").and_then(serde_json::Value::as_array) {
            self.targets.extend(a.iter().map(BlockTarget::from_json));
        }
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): BLOCK_TARGETS → targets.addAll(...)
            StepParameter::BlockTargets(v) => { self.targets.extend(v.iter().cloned()); true }
            // Java setParameter: PLAYER_ID_TO_REMOVE → remove the matching target
            // (consume() is mirrored separately via consumes_parameter below).
            StepParameter::PlayerIdToRemove(v) => {
                if let Some(pos) = self.targets.iter().position(|t| t.get_player_id().map(|p| p == v).unwrap_or(false)) {
                    self.targets.remove(pos);
                }
                true
            }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::PlayerIdToRemove(_))
    }
}

impl StepMultipleBlockFork {
    fn execute_step(&self, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: groupedTargets = targets.stream().collect(groupingBy(BlockTarget::getKind))
        let kind_of = |t: &BlockTarget| t.get_kind().unwrap_or(BlockKind::BLOCK);
        let block_group: Vec<BlockTarget> =
            self.targets.iter().filter(|t| kind_of(t) == BlockKind::BLOCK).cloned().collect();
        let stab_group: Vec<BlockTarget> =
            self.targets.iter().filter(|t| kind_of(t) == BlockKind::STAB).cloned().collect();

        let mut outcome = StepOutcome::next();

        if !block_group.is_empty() {
            let mut seq: Vec<SequenceStep> = Vec::new();
            seq.push(SequenceStep::with_params(
                StepId::DauntlessMultiple,
                vec![StepParameter::BlockTargets(block_group.clone())],
            ));
            seq.push(SequenceStep::new(StepId::DoubleStrength));
            for target in &block_group {
                let id = match target.get_player_id() { Some(i) => i.clone(), None => continue };
                seq.push(SequenceStep::with_params(
                    StepId::SetDefender,
                    vec![StepParameter::BlockDefenderId(id)],
                ));
                seq.push(SequenceStep::new(StepId::Trickster));
                seq.push(SequenceStep::new(StepId::CatchScatterThrowIn));
            }
            seq.push(SequenceStep::with_params(
                StepId::BlockRollMultiple,
                vec![
                    StepParameter::BlockTargets(block_group.clone()),
                    StepParameter::ParametersToConsume(params_to_consume()),
                ],
            ));
            outcome = outcome.push_seq(seq);
        }

        // Java: Collections.reverse(stabGroup); then one pushed sequence per target.
        if !stab_group.is_empty() {
            for target in stab_group.iter().rev() {
                let id = match target.get_player_id() { Some(i) => i.clone(), None => continue };
                let seq = vec![
                    SequenceStep::with_params(
                        StepId::SetDefender,
                        vec![StepParameter::BlockDefenderId(id.clone())],
                    ),
                    SequenceStep::new(StepId::Trickster),
                    SequenceStep::new(StepId::CatchScatterThrowIn),
                    SequenceStep::with_params(
                        StepId::Stab,
                        vec![StepParameter::GotoLabelOnSuccess("NEXT".into())],
                    ),
                    SequenceStep::new(StepId::HandleDropPlayerContext),
                    SequenceStep { push_log: None,
                        step_id: StepId::ReportStabInjury,
                        label: Some("NEXT".into()),
                        params: vec![StepParameter::PlayerId(id.clone())],
                    },
                    SequenceStep::with_params(
                        StepId::ConsumeParameter,
                        vec![StepParameter::ParametersToConsume(params_to_consume())],
                    ),
                ];
                outcome = outcome.push_seq(seq);
                if let Some(state) = target.get_original_player_state() {
                    outcome = outcome.publish(StepParameter::OldDefenderState(state));
                }
                outcome = outcome.publish(StepParameter::UsingStab(true));
            }
        }

        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java bb2020 `StepMultipleBlockFork.toJsonValue` (:134-140) and `initFrom` (:143-151).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let targets = vec![BlockTarget::block("d1"), BlockTarget::new("d2", BlockKind::STAB, None)];
        let step = StepMultipleBlockFork::new(targets.clone());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["selectedBlockTargets"],
            serde_json::json!([targets[0].to_json_value(), targets[1].to_json_value()]));
        assert_eq!(obj["selectedBlockTargets"][1]["playerId"], "d2");
        let mut back = StepMultipleBlockFork::default();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.targets.len(), 2);
        assert_eq!(back.targets[1].get_player_id().map(|p| p.as_str()), Some("d2"));
        assert_eq!(back.targets[1].get_kind(), Some(BlockKind::STAB));
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.multiblock.StepMultipleBlockFork`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::MultipleBlockFork, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::multiblock::step_multiple_block_fork::"));
    }

    /// The STAB group gets its own sequence per target, ending in REPORT_STAB_INJURY - the only
    /// route that step has into a game.
    #[test]
    fn stab_target_gets_a_report_stab_injury_sequence() {
        let mut game = make_game();
        let step = StepMultipleBlockFork::new(vec![
            BlockTarget::block("blocked"),
            BlockTarget::new("stabbed", BlockKind::STAB, None),
        ]);
        let out = step.execute_step(&mut game, &mut GameRng::new(0));

        let stab_seq = out.pushes.iter()
            .find(|s| s.iter().any(|e| e.step_id == StepId::ReportStabInjury))
            .expect("the STAB target must get a ReportStabInjury sequence");
        let ids: Vec<_> = stab_seq.iter().map(|e| e.step_id).collect();
        assert_eq!(ids, vec![
            StepId::SetDefender, StepId::Trickster, StepId::CatchScatterThrowIn,
            StepId::Stab, StepId::HandleDropPlayerContext, StepId::ReportStabInjury,
            StepId::ConsumeParameter,
        ], "Java bb2020 order");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(true))));

        // The BLOCK target still drives the main sequence, and it has NO PickUp in BB2020.
        let block_seq = out.pushes.iter()
            .find(|s| s.iter().any(|e| e.step_id == StepId::BlockRollMultiple))
            .expect("the BLOCK group must still drive a block sequence");
        assert!(!block_seq.iter().any(|e| e.step_id == StepId::PickUp),
            "PICK_UP is BB2025-only; the bb2020 fork has none");
    }

    /// Java: `parameterToConsume` holds USING_STAB in this edition.
    #[test]
    fn the_consume_list_holds_using_stab() {
        assert!(params_to_consume().contains(&std::mem::discriminant(&StepParameter::UsingStab(true))));
        assert_eq!(params_to_consume().len(), 9);
    }

    /// Java: `if (blockGroup != null && !blockGroup.isEmpty())` — no targets, nothing pushed.
    #[test]
    fn start_no_targets_pushes_nothing() {
        let mut game = make_game();
        let mut step = StepMultipleBlockFork::default();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
    }

    #[test]
    fn start_with_targets_pushes_sequence() {
        let mut game = make_game();
        let mut step = StepMultipleBlockFork::new(vec!["p1".into(), "p2".into()]);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1, "should push one sequence");
        // DauntlessMultiple + DoubleStrength + 3 steps per target + BlockRollMultiple = 9
        assert_eq!(out.pushes[0].len(), 9);
    }

    #[test]
    fn player_id_to_remove_drops_the_target_and_is_consumed() {
        let mut step = StepMultipleBlockFork::new(vec!["a".into(), "b".into()]);
        let param = StepParameter::PlayerIdToRemove("a".into());
        assert!(step.set_parameter(&param));
        assert!(step.consumes_parameter(&param));
        assert_eq!(step.targets.len(), 1);
        assert_eq!(step.targets[0].get_player_id().map(|p| p.as_str()), Some("b"));
    }
}
