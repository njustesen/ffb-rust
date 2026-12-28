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

use crate::enums::{Label, ParamKey, StepId};

/// Most entries the stack can hold. F1.3 measures the real maximum; an overflow is reported by
/// `push`, never silent.
pub const STACK_CAP: usize = 192;

/// Payload words per entry.
pub const PAYLOAD: usize = 6;

/// `DriverStepEntry.re_pushed`: the step re-inserted itself under a sequence it pushed.
pub const F_RE_PUSHED: u8 = 1 << 0;
/// The entry received a parameter its step kind cannot store yet (the kind is not ported).
pub const F_STALE: u8 = 1 << 1;
/// (m37 r14) A continuation entry: payload words of the step entry directly above it (or of
/// the current step, when it is the stack top) that the entry does not hold. Its `step` is its
/// owner's kind; it receives no parameter and never runs: the machine takes the continuation
/// entries off the stack into [`crate::machine::Fx`] before its owner runs and puts back what
/// the owner leaves there while the owner stays current (`machine::Fx::conts`). No engine step
/// has one: the bridge leaves them out of every comparison.
pub const F_CONT: u8 = 1 << 3;
/// Free for the step kind, as `Entry::phase` is (a ninth bit for it). The machine never reads
/// or writes it (bit 2 is `machine::F_SELF_ON_STACK`). Used by `steps::end_moving`.
pub const F_STEP: u8 = 1 << 7;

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

/// Per parameter key, which entries of one pushed sequence take it: bit `j` stands for the
/// entry `j` places above the sequence's lowest entry (its last step). Made once per sequence
/// template (`seq.rs`) from the same `takes` the publish walk asks.
pub type KeyMasks = [u64; ParamKey::COUNT];

/// Most entries a sequence pushed with masks can have (the bits of a mask).
pub const MASKED_LEN: usize = 64;

/// A run of stack entries that were pushed as one sequence with its [`KeyMasks`]: the entries
/// `base .. base + len`. An entry's step kind never changes while it is on the stack, so the
/// masks stay true for as long as the entries are there.
#[derive(Clone, Copy)]
struct Seg {
    base: u8,
    len: u8,
    masks: Option<&'static KeyMasks>,
}

/// Runs the stack remembers. When more are pushed, the lowest is forgotten: its entries are
/// then walked one by one, as every entry outside a run is.
const SEGS: usize = 12;

#[derive(Clone, Copy)]
pub struct Stack {
    n: u16,
    /// The runs, lowest first; they do not overlap. A run may reach above the length after a
    /// pop (it is cut down by the next push and by every reader).
    nseg: u8,
    /// The mark of a stack whose entries are known ([`Stack::mark`]); 0 = nothing known. Every
    /// method that can change an entry or the length sets it back to 0, so a mark other than 0
    /// says: the entries are still the ones the stack held when it was marked. A copy carries
    /// the mark of its source.
    mark: u8,
    seg: [Seg; SEGS],
    e: [Entry; STACK_CAP],
}

impl Stack {
    pub const fn new() -> Stack {
        Stack { n: 0, nseg: 0, mark: 0, seg: [Seg { base: 0, len: 0, masks: None }; SEGS], e: [Entry::new(StepId::NoOp); STACK_CAP] }
    }

    /// Makes this stack equal to `o` by copying the entries `o` holds and no more. (The slots
    /// above the length are never read: every reader goes through the length.)
    #[inline]
    pub fn copy_from(&mut self, o: &Stack) {
        let n = o.n as usize;
        self.e[..n].copy_from_slice(&o.e[..n]);
        self.n = o.n;
        self.nseg = o.nseg;
        self.mark = o.mark;
        self.seg = o.seg;
    }

    /// The mark (see the field); 0 when nothing is known of the entries.
    #[inline]
    pub const fn mark(&self) -> u8 {
        self.mark
    }

    /// Marks the stack as it stands. The mark lasts until the next change of an entry or of the
    /// length. For the owner of a constant stack (`fastpath.rs`), which gives each constant its
    /// own mark: a stack that carries the mark is a copy of that constant.
    #[inline]
    pub fn set_mark(&mut self, mark: u8) {
        self.mark = mark;
    }

    /// Cuts the runs down to the length: called before entries are added, so no run ever
    /// covers an entry it was not pushed with.
    #[inline]
    fn trim(&mut self) {
        let n = self.n as usize;
        while self.nseg > 0 {
            let s = &mut self.seg[self.nseg as usize - 1];
            if s.base as usize >= n {
                self.nseg -= 1;
            } else {
                if s.base as usize + s.len as usize > n {
                    s.len = (n - s.base as usize) as u8;
                }
                break;
            }
        }
    }

    /// [`Stack::push_sequence`] with the takers of every key among the sequence's entries
    /// (bit `j` of a mask: `seq[seq.len() - 1 - j]`).
    #[must_use]
    pub fn push_masked(&mut self, seq: &[Entry], masks: &'static KeyMasks) -> bool {
        let n = self.n as usize;
        if !self.push_sequence(seq) {
            return false;
        }
        // (`push_sequence` cut the runs down to `n`.) A sequence too long for a mask stays
        // plain entries.
        if !seq.is_empty() && seq.len() <= MASKED_LEN {
            if self.nseg as usize == SEGS {
                self.seg.copy_within(1.., 0);
                self.nseg -= 1;
            }
            self.seg[self.nseg as usize] = Seg { base: n as u8, len: seq.len() as u8, masks: Some(masks) };
            self.nseg += 1;
        }
        true
    }

    /// Calls `f` on the entries that take `key`, top down, until `f` answers `true` (stop).
    /// `takes` is asked for the entries outside the runs; inside a run its mask answers. (A
    /// build with debug assertions holds every mask bit to `takes`.) The answer: how many
    /// entries `takes` was asked for.
    #[inline]
    pub fn walk_takers(&mut self, key: ParamKey, takes: impl Fn(StepId) -> bool, mut f: impl FnMut(&mut Entry) -> bool) -> usize {
        self.mark = 0;
        let mut asked = 0;
        // The entries from `hi` up are done.
        let mut hi = self.n as usize;
        let mut s = self.nseg as usize;
        while s > 0 {
            s -= 1;
            let Seg { base, len, masks } = self.seg[s];
            let (base, Some(masks)) = (base as usize, masks) else { continue };
            if base >= hi {
                continue;
            }
            let end = (base + len as usize).min(hi);
            // The plain entries above the run.
            let mut i = hi;
            while i > end {
                i -= 1;
                asked += 1;
                if takes(self.e[i].step) && f(&mut self.e[i]) {
                    return asked;
                }
            }
            let live = end - base;
            let mut m = masks[key as usize] & (u64::MAX >> (64 - live));
            #[cfg(debug_assertions)]
            for j in 0..live {
                assert!(m >> j & 1 == takes(self.e[base + j].step) as u64, "the mask of {:?} for {key:?}", self.e[base + j].step);
            }
            while m != 0 {
                let j = 63 - m.leading_zeros() as usize;
                m &= !(1 << j);
                if f(&mut self.e[base + j]) {
                    return asked;
                }
            }
            hi = base;
        }
        let mut i = hi;
        while i > 0 {
            i -= 1;
            asked += 1;
            if takes(self.e[i].step) && f(&mut self.e[i]) {
                return asked;
            }
        }
        asked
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
        self.mark = 0;
        &mut self.e[..self.n as usize]
    }

    /// `DriverStepStack::push`. `false` when the stack is full.
    #[inline]
    #[must_use]
    pub fn push(&mut self, entry: Entry) -> bool {
        if self.n as usize == STACK_CAP {
            return false;
        }
        self.mark = 0;
        self.trim();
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
        self.mark = 0;
        self.trim();
        // One pass over two slices of the same length (no index to check, the length written
        // once): the sequence's last step lowest.
        let n = self.n as usize;
        for (d, s) in self.e[n..n + seq.len()].iter_mut().zip(seq.iter().rev()) {
            *d = *s;
        }
        self.n = (n + seq.len()) as u16;
        true
    }

    /// `DriverStepStack::pop`.
    #[inline]
    pub fn pop(&mut self) -> Option<Entry> {
        if self.n == 0 {
            None
        } else {
            self.mark = 0;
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
        self.mark = 0;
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
        // The runs from `index` up move with their entries; a run `index` falls into keeps its
        // lower part (the entries above it are plain from now on).
        self.mark = 0;
        self.trim();
        let mut s = 0;
        while s < self.nseg as usize {
            let seg = &mut self.seg[s];
            if seg.base as usize >= index {
                seg.base += 1;
            } else if seg.base as usize + seg.len as usize > index {
                seg.len = (index - seg.base as usize) as u8;
            }
            s += 1;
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
        self.mark = 0;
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
        self.mark = 0;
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

    /// A toy interest: which kinds take which key.
    fn toy_takes(step: StepId, key: ParamKey) -> bool {
        (step as usize * 7 + key as usize * 3) % 4 == 0
    }

    fn toy_masks(seq: &[Entry]) -> &'static KeyMasks {
        let keys = [ParamKey::EndTurn, ParamKey::MoveStack, ParamKey::CoordinateTo, ParamKey::GotoLabel, ParamKey::FoulDoubles];
        let mut masks = [0u64; ParamKey::COUNT];
        for key in keys {
            for j in 0..seq.len().min(MASKED_LEN) {
                masks[key as usize] |= (toy_takes(seq[seq.len() - 1 - j].step, key) as u64) << j;
            }
        }
        Box::leak(Box::new(masks))
    }

    /// `walk_takers` visits exactly the entries a walk over every entry would deliver to, in
    /// the same order, and stops where that walk stops: on stacks built by random pushes (with
    /// and without masks), pops, gotos, cuts, inserts and clears, more runs than the stack
    /// remembers included.
    #[test]
    fn the_walk_over_takers_equals_the_walk_over_every_entry() {
        struct Rng(u64);
        impl Rng {
            fn below(&mut self, n: u64) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0 % n
            }
        }
        let keys = [ParamKey::EndTurn, ParamKey::MoveStack, ParamKey::CoordinateTo, ParamKey::GotoLabel, ParamKey::FoulDoubles];
        let labels = [Label::None, Label::None, Label::END, Label::END_MOVING, Label::FALL_DOWN];
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        let mut s = Stack::new();
        let mut serial = 0i16;
        let (mut walks, mut masked_hits, mut deep) = (0, 0, 0);
        for _ in 0..40_000 {
            let mut seq = [Entry::new(StepId::NoOp); 70];
            let len = match r.below(6) {
                0 => 1,
                1 => 64,
                2 => 70,
                _ => 1 + r.below(12) as usize,
            };
            for e in seq.iter_mut().take(len) {
                serial = serial.wrapping_add(1);
                *e = Entry::labelled(StepId::ALL[r.below(StepId::COUNT as u64) as usize], labels[r.below(5) as usize]).with(0, serial);
            }
            match r.below(12) {
                0..=2 => {
                    let masks = toy_masks(&seq[..len]);
                    let _ = s.push_masked(&seq[..len], masks);
                }
                3 => {
                    let _ = s.push_sequence(&seq[..len.min(5)]);
                }
                4 => {
                    let _ = s.push(seq[0]);
                }
                5 | 6 => {
                    for _ in 0..r.below(20) {
                        s.pop();
                    }
                }
                7 => {
                    let _ = s.goto_label(labels[2 + r.below(3) as usize]);
                }
                8 => s.cleanup(labels[2 + r.below(3) as usize]),
                9 | 10 => {
                    let at = r.below(s.len() as u64 + 1) as usize;
                    let _ = s.insert(at, seq[0]);
                }
                _ => {
                    if r.below(6) == 0 {
                        s.clear();
                    }
                }
            }
            deep += (s.nseg as usize == SEGS) as u32;
            for key in keys {
                // Stop after the `stop`-th taker (the consumer), or never.
                let stop = r.below(4) as usize;
                let mut want = Vec::new();
                for e in s.entries().iter().rev() {
                    if toy_takes(e.step, key) {
                        want.push(*e);
                        if want.len() == stop {
                            break;
                        }
                    }
                }
                let mut got = Vec::new();
                let before = s.entries().to_vec();
                s.walk_takers(key, |step| toy_takes(step, key), |e| {
                    got.push(*e);
                    got.len() == stop
                });
                assert_eq!(got, want, "{key:?}");
                assert_eq!(s.entries(), &before[..]);
                walks += 1;
                masked_hits += (!want.is_empty() && s.nseg > 0) as u32;
            }
        }
        assert!(walks == 200_000 && masked_hits > 20_000 && deep > 100, "{walks} {masked_hits} {deep}");
    }

    /// A mark lasts exactly as long as the entries: a copy carries it, every method that can
    /// change an entry or the length drops it (also when it then changes nothing it could have).
    #[test]
    fn a_mark_is_dropped_by_every_change() {
        let marked = || {
            let mut s = Stack::new();
            assert!(s.push(Entry::labelled(StepId::EndTurn, Label::END)));
            assert!(s.push_sequence(&seq()));
            assert_eq!(s.mark(), 0);
            s.set_mark(7);
            s
        };
        let s = marked();
        assert_eq!(s.mark(), 7);
        let copy = s;
        assert_eq!(copy.mark(), 7);
        let mut into = Stack::new();
        into.copy_from(&s);
        assert_eq!((into.mark(), into.entries() == s.entries()), (7, true));
        // The readers keep it.
        assert_eq!((s.len(), s.is_empty(), s.peek().map(|e| e.step), s.entries().len(), s.mark()), (5, false, Some(StepId::InitMoving), 5, 7));
        let changes: [(&str, fn(&mut Stack)); 10] = [
            ("push", |s| assert!(s.push(Entry::new(StepId::NoOp)))),
            ("push_sequence", |s| assert!(s.push_sequence(&seq()))),
            ("push_masked", |s| assert!(s.push_masked(&seq(), toy_masks(&seq())))),
            ("pop", |s| assert!(s.pop().is_some())),
            ("clear", |s| s.clear()),
            ("insert", |s| assert!(s.insert(1, Entry::new(StepId::NoOp)))),
            ("goto_label", |s| assert!(s.goto_label(Label::END))),
            ("cleanup", |s| s.cleanup(Label::FALL_DOWN)),
            ("entries_mut", |s| s.entries_mut()[0].p[0] = 1),
            ("walk_takers", |s| {
                s.walk_takers(ParamKey::EndTurn, |_| true, |e| {
                    e.p[1] = 1;
                    false
                });
            }),
        ];
        for (name, change) in changes {
            let mut s = marked();
            change(&mut s);
            assert_eq!(s.mark(), 0, "{name}");
        }
        // A copy from an unmarked stack is unmarked.
        let mut s = marked();
        s.copy_from(&Stack::new());
        assert_eq!(s.mark(), 0);
    }

    #[test]
    fn an_entry_is_sixteen_bytes() {
        assert_eq!(core::mem::size_of::<Entry>(), 16);
    }
}
