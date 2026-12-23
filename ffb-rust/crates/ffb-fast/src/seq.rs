//! Building a step sequence: `ffb-engine/src/step/generator/sequence.rs` `Sequence`.
//!
//! The engine gives each step of a sequence its parameters through `init_parameter` when the
//! step object is made; here the same happens at once, through `steps::init_param`, so a
//! generator never knows a step's payload layout.

use crate::enums::{Label, ParamKey, StepId};
use crate::machine::Param;
use crate::stack::Entry;

pub struct Seq {
    n: usize,
    e: [Entry; Seq::CAP],
    /// More steps than fit (a defect of the cap, never a game state).
    pub overflow: bool,
}

impl Seq {
    pub const CAP: usize = 64;

    pub const fn new() -> Seq {
        Seq { n: 0, e: [Entry::new(StepId::NoOp); Seq::CAP], overflow: false }
    }

    fn put(&mut self, mut entry: Entry, params: &[(ParamKey, i32)]) {
        for &(key, v) in params {
            crate::steps::init_param(&mut entry, &Param { key, v });
        }
        // A build-time parameter does not make an unported step's payload stale.
        entry.flags &= !crate::stack::F_STALE;
        if self.n == Seq::CAP {
            self.overflow = true;
        } else {
            self.e[self.n] = entry;
            self.n += 1;
        }
    }

    /// `Sequence::add`.
    pub fn add(&mut self, step: StepId, params: &[(ParamKey, i32)]) {
        self.put(Entry::new(step), params);
    }

    /// `Sequence::add_labelled`.
    pub fn add_labelled(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        self.put(Entry::labelled(step, label), params);
    }

    /// `Sequence::jump`: a GOTO_LABEL step to `target`.
    pub fn jump(&mut self, target: Label) {
        self.add(StepId::GotoLabel, &[(ParamKey::GotoLabel, target as i32)]);
    }

    /// The steps in authored order (the first runs first).
    pub fn as_slice(&self) -> &[Entry] {
        &self.e[..self.n]
    }
}

impl Default for Seq {
    fn default() -> Self {
        Seq::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::goto_label;

    #[test]
    fn a_sequence_keeps_its_order_labels_and_parameters() {
        let mut s = Seq::new();
        s.add(StepId::InitSelecting, &[(ParamKey::GotoLabelOnEnd, Label::END_SELECTING as i32)]);
        s.jump(Label::NEXT);
        s.add_labelled(StepId::Move, Label::NEXT, &[(ParamKey::MoveStack, 3)]);
        let e = s.as_slice();
        assert_eq!(e.len(), 3);
        assert_eq!(e[0].p[crate::init_selecting::GOTO_ON_END], Label::END_SELECTING as i16);
        assert_eq!((e[1].step, e[1].p[goto_label::GOTO]), (StepId::GotoLabel, Label::NEXT as i16));
        assert_eq!((e[2].step, e[2].label, e[2].flags), (StepId::Move, Label::NEXT, 0));
        assert!(!s.overflow);
    }

    #[test]
    fn too_many_steps_are_reported() {
        let mut s = Seq::new();
        for _ in 0..Seq::CAP + 1 {
            s.add(StepId::NoOp, &[]);
        }
        assert!(s.overflow);
        assert_eq!(s.as_slice().len(), Seq::CAP);
    }
}
