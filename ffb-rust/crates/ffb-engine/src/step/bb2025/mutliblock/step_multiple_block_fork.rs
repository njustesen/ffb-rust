use ffb_model::enums::{BlockResult, PlayerState};
use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{SequenceStep, Step, StepOutcome, StepParameter};
use crate::step::framework::{StepAction, StepId};

/// Java: `parameterToConsume`, fixed set for bb2025 (no USING_STAB: no stab in a multiple block;
/// the bb2020 class, built by the driver for a BB2020 game, has it and a STAB group).
fn params_to_consume() -> Vec<std::mem::Discriminant<StepParameter>> {
    vec![
        std::mem::discriminant(&StepParameter::BlockRoll(vec![])),
        std::mem::discriminant(&StepParameter::BlockResult(BlockResult::Pushback)),
        std::mem::discriminant(&StepParameter::DiceIndex(0)),
        std::mem::discriminant(&StepParameter::NrOfDice(0)),
        std::mem::discriminant(&StepParameter::StartingPushbackSquare(None)),
        std::mem::discriminant(&StepParameter::DefenderPushed(false)),
        std::mem::discriminant(&StepParameter::FollowupChoice(false)),
        std::mem::discriminant(&StepParameter::OldDefenderState(PlayerState::new(0))),
    ]
}

/// Initial fork step for multiple block setup.
///
/// Java executeStep logic:
///   sequence = new Sequence(gameState)
///   sequence.add(DAUNTLESS_MULTIPLE, BLOCK_TARGETS=targets)
///   sequence.add(DOUBLE_STRENGTH)
///   for each target:
///     sequence.add(SET_DEFENDER, BLOCK_DEFENDER_ID=target.playerId)
///     sequence.add(TRICKSTER)
///     sequence.add(PICK_UP, GOTO_LABEL_ON_FAILURE=DROP_FALLING_PLAYERS)
///     sequence.add(CATCH_SCATTER_THROW_IN)
///   sequence.add(BLOCK_ROLL_MULTIPLE, BLOCK_TARGETS=targets, CONSUME_PARAMETER=parameterToConsume)
///   gameState.stepStack.push(sequence)
///   NEXT_STEP
///
/// setParameter:
///   PLAYER_ID_TO_REMOVE: remove target with matching playerId; consume parameter; return true
///
/// init parameters: BLOCK_TARGETS (List<BlockTarget>).
///
/// Java parameterToConsume (fixed set):
///   BLOCK_ROLL, BLOCK_RESULT, DICE_INDEX, NR_OF_DICE, STARTING_PUSHBACK_SQUARE,
///   DEFENDER_PUSHED, FOLLOWUP_CHOICE, OLD_DEFENDER_STATE
///
/// parameterToConsume is wired: passed to BLOCK_ROLL_MULTIPLE step.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.mutliblock.StepMultipleBlockFork`.
pub struct StepMultipleBlockFork {
    /// Java: `targets` is `List<BlockTarget>` — each carries its own `BlockKind`. BB2020's fork
    /// groups on that kind to build a STAB bucket; BB2025's (this one) has no stab in a multiple
    /// block, but the kind must survive the parameter either way.
    pub targets: Vec<ffb_model::model::block_target::BlockTarget>,
}

impl StepMultipleBlockFork {
    pub fn new(targets: Vec<ffb_model::model::block_target::BlockTarget>) -> Self {
        Self { targets }
    }
}

impl Default for StepMultipleBlockFork {
    fn default() -> Self { Self::new(Vec::new()) }
}

impl Step for StepMultipleBlockFork {
    fn id(&self) -> StepId { StepId::MultipleBlockFork }

    /// Java bb2025 `StepMultipleBlockFork.toJsonValue` (:107-113): SELECTED_BLOCK_TARGETS, the
    /// BlockTarget JSON of each target. The fixed `parameterToConsume` set is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("selectedBlockTargets".into(),
            serde_json::Value::Array(self.targets.iter().map(|t| t.to_json_value()).collect()));
    }

    /// Java bb2025 `StepMultipleBlockFork.initFrom` (:116-124): each target added to the list.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        if let Some(a) = obj.get("selectedBlockTargets").and_then(serde_json::Value::as_array) {
            self.targets.extend(a.iter().map(ffb_model::model::block_target::BlockTarget::from_json));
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
        // (BB2020's fork groups targets by BlockKind and gives the STAB group its own sequences;
        // the driver builds that class for a BB2020 game.)
        let mut seq: Vec<SequenceStep> = Vec::new();

        seq.push(SequenceStep::with_params(
            StepId::DauntlessMultiple,
            vec![StepParameter::BlockTargets(self.targets.clone())],
        ));
        seq.push(SequenceStep::new(StepId::DoubleStrength));

        for target in &self.targets {
            let target_id = match target.get_player_id() { Some(id) => id.clone(), None => continue };
            seq.push(SequenceStep::with_params(
                StepId::SetDefender,
                vec![StepParameter::BlockDefenderId(target_id)],
            ));
            seq.push(SequenceStep::new(StepId::Trickster));
            seq.push(SequenceStep::with_params(
                StepId::PickUp,
                vec![StepParameter::GotoLabelOnFailure("DROP_FALLING_PLAYERS".into())],
            ));
            seq.push(SequenceStep::new(StepId::CatchScatterThrowIn));
        }

        seq.push(SequenceStep::with_params(
            StepId::BlockRollMultiple,
            vec![
                StepParameter::BlockTargets(self.targets.clone()),
                StepParameter::ParametersToConsume(params_to_consume()),
            ],
        ));

        StepOutcome::next().push_seq(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// BB2025 is unchanged: no grouping, no stab branch, and it KEEPS its PickUp. This pins the
    /// edition split rather than one side of it.
    #[test]
    fn bb2025_has_no_stab_branch_and_keeps_pick_up() {
        use ffb_model::model::block_kind::BlockKind;
        use ffb_model::model::block_target::BlockTarget;

        let mut game = make_game();
        let step = StepMultipleBlockFork::new(vec![
            BlockTarget::block("a"),
            BlockTarget::new("b", BlockKind::STAB, None),
        ]);
        let out = step.execute_step(&mut game, &mut GameRng::new(0));

        assert!(!out.pushes.iter().flatten().any(|e| e.step_id == StepId::ReportStabInjury),
            "BB2025 has no stab in a multiple block");
        assert!(out.pushes.iter().flatten().any(|e| e.step_id == StepId::PickUp),
            "BB2025 keeps its PICK_UP");
    }

    #[test]
    fn start_no_targets_returns_next_step() {
        let mut game = make_game();
        let mut step = StepMultipleBlockFork::default();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn start_with_targets_pushes_sequence() {
        let mut game = make_game();
        let mut step = StepMultipleBlockFork::new(vec!["p1".into(), "p2".into()]);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1, "should push one sequence");
        // Sequence: DauntlessMultiple + DoubleStrength + 4 steps per target + BlockRollMultiple
        // = 1 + 1 + 2*4 + 1 = 11 steps
        assert_eq!(out.pushes[0].len(), 11);
    }

    #[test]
    fn new_stores_targets() {
        let step = StepMultipleBlockFork::new(vec!["a".into(), "b".into()]);
        assert_eq!(step.targets.len(), 2);
        assert_eq!(step.targets[0].get_player_id().map(|p| p.as_str()), Some("a"));
    }

    #[test]
    fn handle_command_returns_next_step() {
        let mut game = make_game();
        let mut step = StepMultipleBlockFork::new(vec!["p1".into()]);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2025 StepMultipleBlockFork.toJsonValue (:107-113) / initFrom (:116-124).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::model::block_target::BlockTarget;
        let step = StepMultipleBlockFork::new(vec![BlockTarget::block("a1"), BlockTarget::block("a2")]);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let arr = obj["selectedBlockTargets"].as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0], BlockTarget::block("a1").to_json_value());
        let mut back = StepMultipleBlockFork::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.targets.len(), 2);
        assert_eq!(back.targets[1].get_player_id().map(|p| p.as_str()), Some("a2"));
    }
}
