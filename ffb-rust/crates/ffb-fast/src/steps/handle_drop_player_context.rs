//! `StepHandleDropPlayerContext`:
//! `ffb-engine/src/step/bb2025/shared/step_handle_drop_player_context.rs`.
//!
//! Ported: the step without a drop-player context, which goes on and changes nothing.
//!
//! Unported: everything with a context (the fall, the injury, the Pro answer). The fast core
//! holds no context, so DROP_PLAYER_CONTEXT is `Recv::Unknown` and `start` never sees one.
//!
//! No payload. SUCCESSFUL_PRO is consumed as in the engine; the value it carries is used only
//! with a context.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
/// `AbstractStepWithReRoll`'s keys, the context, and the Pro player and skill.
pub const UNSET: &[&str] =
    &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "dropPlayerContext", "playerId", "skill"];

/// `start` (`execute_step`): no context, the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`: both keys are consumed.
pub fn set_param(_e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // A context is not held.
        ParamKey::DropPlayerContext => Recv::Unknown,
        ParamKey::SuccessfulPro => Recv::Consumed,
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

    /// `start_without_context_returns_next`.
    #[test]
    fn without_a_context_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn a_context_stops_native_play_and_a_pro_answer_is_consumed() {
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: 0 }), Recv::Unknown);
        for v in [0, 1] {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v }), Recv::Consumed);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
    }
}
