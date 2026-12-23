//! The step stack (FAST_CORE_SPEC §5.2, revised 2026-12-23: a flat stack first).
//!
//! Re-expresses `DriverStepStack` of `ffb-engine/src/step/driver.rs`: a stack of step entries,
//! the top being the next step to run. A sequence is pushed whole, first step on top. Where the
//! engine boxes a step object per entry, an entry here is 16 bytes: step id, label, flags and a
//! small payload that holds what the engine step keeps in its fields (parameters set at build
//! time or by a publish, and state that survives a wait).
//!
//! The flat form keeps the engine's publish walk, goto and cleanup exactly as they are, which
//! is the part §5.3 names as the largest semantic risk. Folding entries into frames with typed
//! contexts is a tuning step (F15) once the differential runner covers the steps.

use crate::enums::{Label, StepId};

/// Most entries the stack can hold. F1.3 measures the real maximum; an overflow is reported by
/// `push`, never silent.
pub const STACK_CAP: usize = 192;

/// Payload words per entry.
pub const PAYLOAD: usize = 6;

/// `DriverStepEntry.re_pushed`: the step re-inserted itself under a sequence it pushed.
pub const F_RE_PUSHED: u8 = 1 << 0;
/// The entry received a parameter its step kind cannot store yet (the kind is not ported).
pub const F_STALE: u8 = 1 << 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub step: StepId,
    pub label: Label,
    pub flags: u8,
    /// Free for the step kind (for example a sub-state while it waits).
    pub phase: u8,
    /// The step kind's fields; the layout belongs to the step's module.
    pub p: [i16; PAYLOAD],
}

impl Entry {
    pub const fn new(step: StepId) -> Entry {
        Entry { step, label: Label::None, flags: 0, phase: 0, p: [0; PAYLOAD] }
    }

    pub const fn labelled(step: StepId, label: Label) -> Entry {
        Entry { step, label, flags: 0, phase: 0, p: [0; PAYLOAD] }
    }

    /// The same entry with payload word `i` set (for sequence tables).
    pub const fn with(mut self, i: usize, v: i16) -> Entry {
        self.p[i] = v;
        self
    }
}

#[derive(Clone, Copy)]
pub struct Stack {
    n: u16,
    e: [Entry; STACK_CAP],
}

impl Stack {
    pub const fn new() -> Stack {
        Stack { n: 0, e: [Entry::new(StepId::NoOp); STACK_CAP] }
    }

    /// Makes this stack equal to `o` by copying the entries `o` holds and no more. (The slots
    /// above the length are never read: every reader goes through the length.)
    #[inline]
    pub fn copy_from(&mut self, o: &Stack) {
        let n = o.n as usize;
        self.e[..n].copy_from_slice(&o.e[..n]);
        self.n = o.n;
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.n as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// The entries, bottom first (the top is the last).
    #[inline]
    pub fn entries(&self) -> &[Entry] {
        &self.e[..self.n as usize]
    }

    #[inline]
    pub fn entries_mut(&mut self) -> &mut [Entry] {
        &mut self.e[..self.n as usize]
    }

    /// `DriverStepStack::push`. `false` when the stack is full.
    #[inline]
    #[must_use]
    pub fn push(&mut self, entry: Entry) -> bool {
        if self.n as usize == STACK_CAP {
            return false;
        }
        self.e[self.n as usize] = entry;
        self.n += 1;
        true
    }

    /// `DriverStepStack::push_sequence`: the first step of `seq` ends on top.
    #[must_use]
    pub fn push_sequence(&mut self, seq: &[Entry]) -> bool {
        if self.n as usize + seq.len() > STACK_CAP {
            return false;
        }
        let mut i = seq.len();
        while i > 0 {
            i -= 1;
            self.e[self.n as usize] = seq[i];
            self.n += 1;
        }
        true
    }

    /// `DriverStepStack::pop`.
    #[inline]
    pub fn pop(&mut self) -> Option<Entry> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1;
            Some(self.e[self.n as usize])
        }
    }

    #[inline]
    pub fn peek(&self) -> Option<&Entry> {
        self.entries().last()
    }

    /// `DriverStepStack::clear`.
    #[inline]
    pub fn clear(&mut self) {
        self.n = 0;
    }

    /// `DriverStepStack::insert`: put `entry` at position `index` (0 = bottom), moving the
    /// entries from there up by one. `false` when the stack is full.
    #[must_use]
    pub fn insert(&mut self, index: usize, entry: Entry) -> bool {
        let n = self.n as usize;
        if n == STACK_CAP || index > n {
            return false;
        }
        let mut i = n;
        while i > index {
            self.e[i] = self.e[i - 1];
            i -= 1;
        }
        self.e[index] = entry;
        self.n += 1;
        true
    }

    /// `DriverStepStack::goto_label`: pop until the top carries the label. When no entry does,
    /// the stack ends empty and the answer is `false` (the engine reports a driver error).
    pub fn goto_label(&mut self, label: Label) -> bool {
        while self.n > 0 {
            if self.e[self.n as usize - 1].label as u8 == label as u8 && label as u8 != Label::None as u8 {
                return true;
            }
            self.n -= 1;
        }
        false
    }

    /// `DriverStepStack::cleanup_step_stack`: pop down to the topmost entry with the label;
    /// unchanged when there is none or the label is `None`.
    pub fn cleanup(&mut self, label: Label) {
        if label as u8 == Label::None as u8 {
            return;
        }
        let mut i = self.n as usize;
        while i > 0 {
            i -= 1;
            if self.e[i].label as u8 == label as u8 {
                self.n = i as u16 + 1;
                return;
            }
        }
    }
}

impl Default for Stack {
    fn default() -> Self {
        Stack::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &Stack) -> Vec<(StepId, Label)> {
        s.entries().iter().map(|e| (e.step, e.label)).collect()
    }

    fn seq() -> [Entry; 4] {
        [
            Entry::new(StepId::InitMoving),
            Entry::new(StepId::Move),
            Entry::labelled(StepId::FallDown, Label::FALL_DOWN),
            Entry::labelled(StepId::EndMoving, Label::END_MOVING),
        ]
    }

    #[test]
    fn a_pushed_sequence_pops_in_its_own_order() {
        let mut s = Stack::new();
        assert!(s.push_sequence(&seq()));
        assert_eq!(s.len(), 4);
        assert_eq!(s.pop().unwrap().step, StepId::InitMoving);
        assert_eq!(s.pop().unwrap().step, StepId::Move);
        assert_eq!(s.pop().unwrap().step, StepId::FallDown);
        assert_eq!(s.pop().unwrap().step, StepId::EndMoving);
        assert!(s.pop().is_none());
    }

    #[test]
    fn goto_pops_to_the_label_and_keeps_it_on_top() {
        let mut s = Stack::new();
        assert!(s.push(Entry::labelled(StepId::EndTurn, Label::END)));
        assert!(s.push_sequence(&seq()));
        assert!(s.goto_label(Label::END_MOVING));
        assert_eq!(s.peek().unwrap().step, StepId::EndMoving);
        assert_eq!(s.len(), 2);
        // A goto may leave the sequence it started in.
        assert!(s.goto_label(Label::END));
        assert_eq!(s.peek().unwrap().step, StepId::EndTurn);
    }

    #[test]
    fn goto_to_a_missing_label_drains_the_stack() {
        let mut s = Stack::new();
        assert!(s.push_sequence(&seq()));
        assert!(!s.goto_label(Label::PUSHBACK));
        assert!(s.is_empty());
        // No label never matches an unlabelled entry.
        assert!(s.push_sequence(&seq()));
        assert!(!s.goto_label(Label::None));
        assert!(s.is_empty());
    }

    #[test]
    fn cleanup_cuts_to_the_topmost_label_or_leaves_the_stack() {
        let mut s = Stack::new();
        assert!(s.push_sequence(&seq()));
        assert!(s.push_sequence(&seq()));
        s.cleanup(Label::FALL_DOWN);
        assert_eq!(s.len(), 6);
        assert_eq!(s.peek().unwrap().label, Label::FALL_DOWN);
        let before = ids(&s);
        s.cleanup(Label::PUSHBACK);
        assert_eq!(ids(&s), before);
        s.cleanup(Label::None);
        assert_eq!(ids(&s), before);
    }

    #[test]
    fn insert_puts_an_entry_under_the_sequence_pushed_last() {
        let mut s = Stack::new();
        assert!(s.push(Entry::new(StepId::EndTurn)));
        assert!(s.push_sequence(&seq()));
        // The engine's `apply_push_self`: below the 4 entries just pushed.
        let at = s.len() - 4;
        assert!(s.insert(at, Entry::new(StepId::EndBlocking)));
        assert_eq!(s.entries()[0].step, StepId::EndTurn);
        assert_eq!(s.entries()[1].step, StepId::EndBlocking);
        assert_eq!(s.entries()[2].step, StepId::EndMoving);
        assert_eq!(s.peek().unwrap().step, StepId::InitMoving);
    }

    #[test]
    fn a_full_stack_refuses_and_stays_whole() {
        let mut s = Stack::new();
        for _ in 0..STACK_CAP {
            assert!(s.push(Entry::new(StepId::NoOp)));
        }
        assert!(!s.push(Entry::new(StepId::Move)));
        assert!(!s.push_sequence(&seq()));
        assert!(!s.insert(0, Entry::new(StepId::Move)));
        assert_eq!(s.len(), STACK_CAP);
    }

    #[test]
    fn copy_from_gives_the_same_stack_whatever_the_target_held() {
        let mut src = Stack::new();
        assert!(src.push(Entry::labelled(StepId::EndTurn, Label::END)));
        assert!(src.push_sequence(&seq()));
        let mut dst = Stack::new();
        for _ in 0..STACK_CAP {
            assert!(dst.push(Entry::new(StepId::Move).with(2, 7)));
        }
        dst.copy_from(&src);
        assert_eq!(dst.entries(), src.entries());
        // The copy behaves as the source from here on.
        assert!(dst.push(Entry::new(StepId::NoOp)) && src.push(Entry::new(StepId::NoOp)));
        assert!(dst.goto_label(Label::END) && src.goto_label(Label::END));
        assert_eq!(dst.entries(), src.entries());
        let empty = Stack::new();
        dst.copy_from(&empty);
        assert!(dst.is_empty() && dst.pop().is_none());
    }

    #[test]
    fn an_entry_is_sixteen_bytes() {
        assert_eq!(core::mem::size_of::<Entry>(), 16);
    }
}
