//! `StepConsumeParameter`: `ffb-engine/src/step/mixed/shared/step_consume_parameter.rs`. Goes
//! on at once (`start` and `handle_command`) and consumes the parameters of the kinds it was
//! given.
//!
//! The fast core pushes it only below the apothecary step of a player a Pitch Invasion stuns
//! (`apply_kickoff_result`), with INJURY_RESULT to consume: [`PH_INJURY_RESULT`]. The engine's
//! JSON (`stepParameterKeys`) names only the keys of its `consumable_keys` list, which has no
//! INJURY_RESULT, so the bit is not written there (the engine's own copy loses it the same way);
//! a step with any key in that list is not held (`stepParameterKeys` must be unset).

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

/// `Entry::phase`: INJURY_RESULT is consumed.
pub const PH_INJURY_RESULT: u8 = 1;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &["stepParameterKeys"];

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

/// `set_parameter`: a key of the set is consumed; nothing is stored.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::InjuryResult if e.phase & PH_INJURY_RESULT != 0 => Recv::Consumed,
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
}
