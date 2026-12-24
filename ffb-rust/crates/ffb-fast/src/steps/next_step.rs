//! `StepNextStep`: `ffb-engine/src/step/step_next_step.rs`. Goes on and takes nothing (the
//! last step of the SpecialEffect sequence, under its label).

use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` = `handle_command`: the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `set_parameter`: nothing is taken.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}
