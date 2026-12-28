//! `StepConsumeParameter`: `ffb-engine/src/step/mixed/shared/step_consume_parameter.rs`. Goes
//! on at once (`start` and `handle_command`) and consumes the parameters of the kinds it was
//! given.
//!
//! The fast core pushes it in two places:
//!
//! - below the apothecary step of a player a Pitch Invasion stuns (`apply_kickoff_result`), with
//!   INJURY_RESULT to consume: [`PH_INJURY_RESULT`]. The engine's JSON (`stepParameterKeys`)
//!   names only the keys of its `consumable_keys` list, which has no INJURY_RESULT, so the bit is
//!   not written there (the engine's own copy loses it the same way);
//! - at the end of each block a multiple block evaluates (`StepBlockRollMultiple`'s evaluation
//!   sequence), with the eight block keys to consume ([`BLOCK_KEYS`]): BLOCK_RESULT, BLOCK_ROLL,
//!   DEFENDER_PUSHED, DICE_INDEX, FOLLOWUP_CHOICE, NR_OF_DICE, OLD_DEFENDER_STATE and
//!   STARTING_PUSHBACK_SQUARE. PARAMETERS_TO_CONSUME with the value 1 stands for that set
//!   (`steps::multi_block::BLOCK_KEY_SET`); any other set is not held.
//!
//! Payload: word 0 is 1 when the eight block keys are consumed, else 0.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

/// `Entry::phase`: INJURY_RESULT is consumed.
pub const PH_INJURY_RESULT: u8 = 1;

/// Word 0: the block keys are consumed.
pub const BLOCK_SET: usize = 0;

/// The JSON names of the block keys (`stepParameterKeys`, in `StepParameterKey` order).
pub const BLOCK_KEY_NAMES: &[&str] = &[
    "BLOCK_RESULT",
    "BLOCK_ROLL",
    "DEFENDER_PUSHED",
    "DICE_INDEX",
    "FOLLOWUP_CHOICE",
    "NR_OF_DICE",
    "OLD_DEFENDER_STATE",
    "STARTING_PUSHBACK_SQUARE",
];

/// The keys of the block set.
pub const BLOCK_KEYS: [ParamKey; 8] = [
    ParamKey::BlockResult,
    ParamKey::BlockRoll,
    ParamKey::DefenderPushed,
    ParamKey::DiceIndex,
    ParamKey::FollowupChoice,
    ParamKey::NrOfDice,
    ParamKey::OldDefenderState,
    ParamKey::StartingPushbackSquare,
];

pub const FIELDS: &[Field] = &[];
/// `stepParameterKeys` is loaded by the bridge: exactly the block keys, or none.
pub const UNSET: &[&str] = &[];

/// The entry the Pitch Invasion pushes: it consumes INJURY_RESULT.
pub const fn injury_result_consumer() -> Entry {
    let mut e = Entry::new(crate::enums::StepId::ConsumeParameter);
    e.phase = PH_INJURY_RESULT;
    e
}

/// `start` = `handle_command`: the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `set_parameter`: a key of the set is consumed; nothing is stored. PARAMETERS_TO_CONSUME
/// adds its keys (it is not consumed itself).
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ParametersToConsume => {
            match p.v {
                0 => {}
                1 => e.p[BLOCK_SET] = 1,
                // (a) The fast core publishes the two sets it holds only.
                _ => {
                    debug_assert!(false, "a PARAMETERS_TO_CONSUME set that is not held");
                    return Recv::Unknown;
                }
            }
            Recv::Pass
        }
        ParamKey::InjuryResult if e.phase & PH_INJURY_RESULT != 0 => Recv::Consumed,
        k if e.p[BLOCK_SET] != 0 && BLOCK_KEYS.contains(&k) => Recv::Consumed,
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    /// step_consume_parameter.rs `start_returns_next_step`, `consumes_registered_parameter`,
    /// `does_not_consume_unregistered_parameter`: the step goes on; INJURY_RESULT is consumed
    /// when it was given, any other key passes.
    #[test]
    fn consumes_the_injury_result_it_was_given() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = injury_result_consumer();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: 5 }), Recv::Consumed);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        let mut fresh = Entry::new(StepId::ConsumeParameter);
        assert_eq!(set_param(&mut fresh, &Param { key: ParamKey::InjuryResult, v: 5 }), Recv::Pass);
        assert_eq!(fresh, Entry::new(StepId::ConsumeParameter));
    }

    /// `set_parameter` with PARAMETERS_TO_CONSUME: the keys given are consumed after it, the
    /// others pass; the set itself passes.
    #[test]
    fn the_block_keys_are_consumed_once_given() {
        let mut e = Entry::new(StepId::ConsumeParameter);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::NrOfDice, v: 2 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ParametersToConsume, v: 1 }), Recv::Pass);
        for k in BLOCK_KEYS {
            assert_eq!(set_param(&mut e, &Param { key: k, v: 1 }), Recv::Consumed, "{k:?}");
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: 3 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: 3 }), Recv::Pass);
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::ParametersToConsume, v: 2 }));
    }
}
