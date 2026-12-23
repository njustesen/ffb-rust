//! bb2025 `StepPlaceCarriedPlayer`: `ffb-engine/src/step/bb2025/step_place_carried_player.rs`.
//!
//! Ported: the step with no carried player (`FieldModel.carried_player` is `None`), which does
//! nothing and goes on. `Position` holds no carried player, a position that has one is not
//! entered (`ffb-fast-bridge` `convert.rs`), and nothing in the fast core picks a partner up,
//! so in native play there is none.
//!
//! Payload: nothing. The engine step's three fields (the eligible squares, the chosen square,
//! the saved turn mode) are written only after the carried-player check passed.

use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
/// Set (present, not null, not empty) only while a partner is carried.
pub const UNSET: &[&str] = &["fieldCoordinate", "fieldCoordinates", "oldTurnMode"];

/// `start` → `execute_step`: no carried player, next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `handle_command`: only `Action::PlaceCarriedPlayerSquare` runs the step; every other command
/// leaves it waiting. No action kind of the fast core is that command.
pub fn command<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _a: &Action, _fx: &mut Fx) -> Flow {
    Flow::Continue
}

/// The engine step has no `set_parameter`.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{ParamKey, StepId};
    use crate::geom::Path;
    use crate::rules::act;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// step_place_carried_player.rs `execute_step`: without a carried player the step goes on.
    #[test]
    fn no_carried_player_goes_on() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::PlaceCarriedPlayer);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty());
        assert_eq!(e, Entry::new(StepId::PlaceCarriedPlayer));
    }

    /// `handle_command`: a command that is not the square choice leaves the step waiting.
    #[test]
    fn another_command_keeps_waiting() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::PlaceCarriedPlayer);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::END_TURN, 0, 0);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
    }

    #[test]
    fn no_parameter_is_taken() {
        let mut e = Entry::new(StepId::PlaceCarriedPlayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::PlaceCarriedPlayer));
    }
}
