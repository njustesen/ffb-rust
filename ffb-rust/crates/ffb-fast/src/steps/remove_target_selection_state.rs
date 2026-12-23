//! `StepRemoveTargetSelectionState` (mixed/blitz, the BB2025 dispatch):
//! `ffb-engine/src/step/mixed/blitz/step_remove_target_selection_state.rs`.
//!
//! Ported: the step with no target selection state (`FieldModel.target_selection_state` is
//! `None`), which does nothing and goes on. `Position` holds no target selection state, a
//! position that has one is not entered (`ffb-fast-bridge` `convert.rs`), and no ported step
//! makes one (a blitz or gaze declaration is unported in `init_selecting`).
//!
//! With a target selection state the step would need: the state itself (selected player,
//! committed), `remove_all_target_selections` on that player's state word,
//! `mark_skills_tracked_outside_of_activation_and_remove_effects` (enhancement sources), and
//! `ap::HAS_TRIGGERED_EFFECT` for a committed selection.
//!
//! Payload: retain the model data.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::steps::Field;

pub const RETAIN: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("retainModelData", RETAIN)];
pub const UNSET: &[&str] = &[];

/// `start` → `execute_step`: no target selection state, next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter`: RETAIN is stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::Retain {
        e.p[RETAIN] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    /// `no_target_selection_state_returns_next`.
    #[test]
    fn no_target_selection_state_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        for retain in [0, 1] {
            let mut e = Entry::new(StepId::RemoveTargetSelectionState).with(RETAIN, retain);
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e.p[RETAIN], retain);
        }
        assert!(fx.pushed().is_empty());
    }

    /// `set_parameter_retain_stores_value`.
    #[test]
    fn retain_is_stored_and_nothing_else() {
        let mut e = Entry::new(StepId::RemoveTargetSelectionState);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::Retain, v: 1 }), Recv::Pass);
        assert_eq!(e.p[RETAIN], 1);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
