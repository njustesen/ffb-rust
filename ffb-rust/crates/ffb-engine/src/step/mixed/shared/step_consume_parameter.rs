/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.shared.StepConsumeParameter`.
///
/// Absorbs specific parameter variants so they do not propagate further down the stack.
/// The set of variants to absorb is configured at construction time via PARAMETERS_TO_CONSUME
/// init parameters (each carrying a list of `std::mem::Discriminant<StepParameter>` values).
use std::collections::HashSet;
use std::mem::discriminant;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepConsumeParameter` (mixed/shared, BB2020 + BB2025).
pub struct StepConsumeParameter {
    /// Java: `parameterToConsume` — discriminants of StepParameter variants to absorb.
    parameters_to_consume: HashSet<std::mem::Discriminant<StepParameter>>,
}

impl StepConsumeParameter {
    pub fn new() -> Self {
        Self { parameters_to_consume: HashSet::new() }
    }
}

/// The Java `StepParameterKey` name of each StepParameter variant a sequence asks this step to
/// consume (the PARAMETERS_TO_CONSUME lists of the multiple-block forks and
/// StepApplyKickoffResult), in StepParameterKey declaration order. Rust keeps the keys as variant
/// discriminants, so the name is found by a sample value of the variant.
fn consumable_keys() -> Vec<(std::mem::Discriminant<StepParameter>, &'static str)> {
    use ffb_model::enums::{BlockResult, PlayerState};
    use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
    vec![
        (discriminant(&StepParameter::BlockResult(BlockResult::Pushback)), "BLOCK_RESULT"),
        (discriminant(&StepParameter::BlockRoll(vec![])), "BLOCK_ROLL"),
        (discriminant(&StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchBomb)), "CATCH_SCATTER_THROW_IN_MODE"),
        (discriminant(&StepParameter::DefenderPushed(false)), "DEFENDER_PUSHED"),
        (discriminant(&StepParameter::DiceIndex(0)), "DICE_INDEX"),
        (discriminant(&StepParameter::EndTurn(false)), "END_TURN"),
        (discriminant(&StepParameter::FollowupChoice(false)), "FOLLOWUP_CHOICE"),
        (discriminant(&StepParameter::FoulerHasBall(false)), "FOULER_HAS_BALL"),
        (discriminant(&StepParameter::NrOfDice(0)), "NR_OF_DICE"),
        (discriminant(&StepParameter::OldDefenderState(PlayerState::new(0))), "OLD_DEFENDER_STATE"),
        (discriminant(&StepParameter::StartingPushbackSquare(None)), "STARTING_PUSHBACK_SQUARE"),
        (discriminant(&StepParameter::UsingStab(false)), "USING_STAB"),
    ]
}

impl Default for StepConsumeParameter {
    fn default() -> Self { Self::new() }
}

impl Step for StepConsumeParameter {
    fn id(&self) -> StepId { StepId::ConsumeParameter }

    /// Java `toJsonValue` (StepConsumeParameter.java:71-78): STEP_PARAMETER_KEYS, the
    /// `StepParameterKey.name()` of each key to consume. Java's set is a HashSet of enums
    /// (identity-hash order, not reproducible); Rust writes StepParameterKey declaration order.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let keys: Vec<String> = consumable_keys().into_iter()
            .filter(|(d, _)| self.parameters_to_consume.contains(d))
            .map(|(_, name)| name.to_string()).collect();
        obj.insert("stepParameterKeys".into(), crate::step::step_json::strings(Some(&keys)));
    }

    /// Java `initFrom` (StepConsumeParameter.java:81-86): STEP_PARAMETER_KEYS added to the set
    /// (`StepParameterKey.valueOf`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let names = crate::step::step_json::JsonIn(obj).strings("stepParameterKeys").unwrap_or_default();
        for (d, name) in consumable_keys() {
            if names.iter().any(|n| n == name) {
                self.parameters_to_consume.insert(d);
            }
        }
    }

    fn start(&mut self, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }

    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::next()
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::ParametersToConsume(keys) => {
                for k in keys { self.parameters_to_consume.insert(k.clone()); }
                true
            }
            other => self.parameters_to_consume.contains(&discriminant(other)),
        }
    }

    // Java: setParameter consume()s every key contained in parameterToConsume (dynamic
    // set, not a fixed key list).
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        self.parameters_to_consume.contains(&discriminant(param))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;
    use ffb_model::model::game::Game;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_step() {
        let mut step = StepConsumeParameter::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, crate::step::framework::StepAction::NextStep));
    }

    #[test]
    fn consumes_registered_parameter() {
        let mut step = StepConsumeParameter::new();
        let marker = StepParameter::EndTurn(false);
        step.set_parameter(&StepParameter::ParametersToConsume(vec![
            std::mem::discriminant(&marker),
        ]));
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn does_not_consume_unregistered_parameter() {
        let mut step = StepConsumeParameter::new();
        let marker = StepParameter::EndTurn(false);
        step.set_parameter(&StepParameter::ParametersToConsume(vec![
            std::mem::discriminant(&marker),
        ]));
        // EndPlayerAction not registered → not consumed
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(false)));
    }

    #[test]
    fn parameters_to_consume_itself_is_consumed() {
        let mut step = StepConsumeParameter::new();
        let consumed = step.set_parameter(&StepParameter::ParametersToConsume(vec![]));
        assert!(consumed);
    }

    #[test]
    fn multiple_parameter_kinds_registered() {
        let mut step = StepConsumeParameter::new();
        step.set_parameter(&StepParameter::ParametersToConsume(vec![
            std::mem::discriminant(&StepParameter::EndTurn(false)),
            std::mem::discriminant(&StepParameter::EndPlayerAction(false)),
        ]));
        assert!(step.set_parameter(&StepParameter::EndTurn(false)));
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(false)));
        assert!(!step.set_parameter(&StepParameter::AdminMode(false)));
    }

    #[test]
    fn json_round_trip_step_parameter_keys() {
        // Java StepConsumeParameter.toJsonValue :74-75: the StepParameterKey names.
        let mut step = StepConsumeParameter::new();
        step.set_parameter(&StepParameter::ParametersToConsume(vec![
            std::mem::discriminant(&StepParameter::UsingStab(false)),
            std::mem::discriminant(&StepParameter::BlockRoll(vec![])),
        ]));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["stepParameterKeys"], serde_json::json!(["BLOCK_ROLL", "USING_STAB"]));
        // Java initFrom :83-84.
        let mut back = StepConsumeParameter::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.consumes_parameter(&StepParameter::UsingStab(true)));
        assert!(back.consumes_parameter(&StepParameter::BlockRoll(vec![1])));
        assert!(!back.consumes_parameter(&StepParameter::EndTurn(true)));
    }
}
