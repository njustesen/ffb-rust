//! Building a step sequence: `ffb-engine/src/step/generator/sequence.rs` `Sequence`.
//!
//! The engine gives each step of a sequence its parameters through `init_parameter` when the
//! step object is made; here the same happens at once, through `steps::init_param`, so a
//! generator never knows a step's payload layout.

use crate::enums::{Label, ParamKey, StepId};
use crate::machine::{Fx, Param};
use crate::stack::{Entry, KeyMasks};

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

/// The entry `Seq::add_labelled(step, label, params)` makes.
#[inline]
fn built(step: StepId, label: Label, params: &[(ParamKey, i32)]) -> Entry {
    let mut entry = Entry::labelled(step, label);
    for &(key, v) in params {
        crate::steps::init_param(&mut entry, &Param { key, v });
    }
    entry.flags &= !crate::stack::F_STALE;
    entry
}

/// What a generator writes its sequence to. A generator is one function over a `Builder`, run
/// in one of two ways:
///
/// - **whole** (`Builder::whole`): every step is built into a [`Seq`], as the engine's
///   `Sequence` does. This is the reference, and it makes the generator's templates.
/// - **patch** (`Builder::patch`): the sequence is already there as a copy of a template the
///   same generator built whole (for other parameters of the same *shape*); only the steps
///   the generator marks as varying ([`Builder::var`], [`Builder::var_labelled`]) are built
///   again. The steps are counted and a varying step is checked against the copy (step kind
///   and label); a generator whose steps do not line up with the template reports it
///   ([`Builder::fits`]) and the caller builds the sequence whole. A build with debug
///   assertions compares every patched copy with the sequence built whole ([`emit`]).
///
/// The contract of a generator: for two parameter sets of one shape, a step added with `add`,
/// `add_labelled` or `jump` is the same entry. `seqs.rs` tests it for every generator.
pub struct Builder<'a> {
    whole: Option<&'a mut Seq>,
    dst: &'a mut [Entry],
    i: usize,
    bad: bool,
}

impl<'a> Builder<'a> {
    pub fn whole(seq: &'a mut Seq) -> Builder<'a> {
        Builder { whole: Some(seq), dst: &mut [], i: 0, bad: false }
    }

    pub fn patch(dst: &'a mut [Entry]) -> Builder<'a> {
        Builder { whole: None, dst, i: 0, bad: false }
    }

    /// A patch run met exactly the steps of the copy it patched. (True for a whole run.)
    pub fn fits(&self) -> bool {
        !self.bad && (self.whole.is_some() || self.i == self.dst.len())
    }

    /// A step of a whole run. Kept out of line: the patch run is the hot one, and a generator
    /// is compiled once for both.
    #[inline(never)]
    fn put_whole(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        if let Some(seq) = self.whole.as_mut() {
            seq.put(Entry::labelled(step, label), params);
        }
    }

    /// In a patch run a fixed step is only counted: the copy already holds it. That it is the
    /// same step is the generator's contract, which a build with debug assertions holds in
    /// full at every [`emit`] (the patched copy against the sequence built whole) and
    /// `seqs.rs` tests for every generator; here only the number of steps is checked
    /// ([`Builder::fits`]).
    #[inline(always)]
    fn fixed(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        if self.whole.is_some() {
            self.put_whole(step, label, params);
            return;
        }
        self.i += 1;
    }

    #[inline(always)]
    fn varying(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        if self.whole.is_some() {
            self.put_whole(step, label, params);
            return;
        }
        match self.dst.get_mut(self.i) {
            Some(e) if e.step as u8 == step as u8 && e.label as u8 == label as u8 => {
                *e = built(step, label, params);
                self.i += 1;
            }
            _ => self.bad = true,
        }
    }

    /// `Sequence::add`, for a step whose parameters are the same for every parameter set of
    /// the generator's shape.
    #[inline]
    pub fn add(&mut self, step: StepId, params: &[(ParamKey, i32)]) {
        self.fixed(step, Label::None, params);
    }

    /// `Sequence::add_labelled`, likewise.
    #[inline]
    pub fn add_labelled(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        self.fixed(step, label, params);
    }

    /// `Sequence::add`, for a step whose parameters vary within the shape.
    #[inline]
    pub fn var(&mut self, step: StepId, params: &[(ParamKey, i32)]) {
        self.varying(step, Label::None, params);
    }

    /// `Sequence::add_labelled`, for a step whose parameters vary within the shape.
    #[inline]
    pub fn var_labelled(&mut self, step: StepId, label: Label, params: &[(ParamKey, i32)]) {
        self.varying(step, label, params);
    }

    /// `Sequence::jump`: a GOTO_LABEL step to `target`, the same for the whole shape.
    #[inline]
    pub fn jump(&mut self, target: Label) {
        self.add(StepId::GotoLabel, &[(ParamKey::GotoLabel, target as i32)]);
    }
}

/// What a template holds: the sequence built whole, and for every parameter key which of its
/// steps take it (`interest::key_masks`). A patch changes payloads, never a step kind, so the
/// masks are those of every sequence made from the template.
pub struct Tmpl {
    seq: Seq,
    masks: KeyMasks,
}

impl Tmpl {
    /// The steps in authored order.
    pub fn as_slice(&self) -> &[Entry] {
        self.seq.as_slice()
    }
}

/// A generator's template for one shape: made once, on first use.
pub type Template = std::sync::OnceLock<Tmpl>;

/// Pushes a generator's sequence through `fx`: a copy of the template, patched by the
/// generator; built whole when the generator does not fit the template (which no generator
/// does that keeps the contract of [`Builder`]).
#[inline]
pub fn emit(fx: &mut Fx, template: &'static Template, build: impl Fn(&mut Builder)) {
    crate::counters::add(crate::counters::EMITS, 1);
    let t0 = crate::counters::now();
    emit_patched(fx, template, build, false);
    crate::counters::lap(crate::counters::NS_EMIT, t0);
}

/// [`emit`] as `StepOutcome::then_push`: the push keeps its place among the ordered effects
/// (`Fx::then_push`).
#[inline]
pub fn emit_ordered(fx: &mut Fx, template: &'static Template, build: impl Fn(&mut Builder)) {
    crate::counters::add(crate::counters::EMITS, 1);
    let t0 = crate::counters::now();
    emit_patched(fx, template, build, true);
    crate::counters::lap(crate::counters::NS_EMIT, t0);
}

#[inline]
fn emit_patched(fx: &mut Fx, template: &'static Template, build: impl Fn(&mut Builder), ordered: bool) {
    let tmpl = template.get_or_init(|| {
        let mut seq = Seq::new();
        build(&mut Builder::whole(&mut seq));
        let masks = crate::interest::key_masks(seq.as_slice());
        Tmpl { seq, masks }
    });
    let t = &tmpl.seq;
    if !t.overflow {
        let dst = if ordered { fx.then_push_masked(t.as_slice(), &tmpl.masks) } else { fx.push_masked(t.as_slice(), &tmpl.masks) };
        if dst.len() != t.n {
            // The effects buffer is full; `fx` holds the overflow mark.
            return;
        }
        let mut b = Builder::patch(dst);
        build(&mut b);
        if b.fits() {
            // The whole contract of a generator, where it is affordable: the patched copy is
            // the sequence built whole, entry for entry.
            #[cfg(debug_assertions)]
            {
                let mut whole = Seq::new();
                build(&mut Builder::whole(&mut whole));
                let n = fx.pushed().len();
                assert!(
                    n >= t.n && fx.pushed()[n - t.n..] == *whole.as_slice(),
                    "a generator's patched template differs from its sequence built whole"
                );
            }
            return;
        }
        fx.unpush();
    }
    if ordered {
        emit_whole_ordered(fx, build);
    } else {
        emit_whole(fx, build);
    }
}

/// Pushes a generator's sequence built whole (the reference path).
#[inline(never)]
pub fn emit_whole(fx: &mut Fx, build: impl Fn(&mut Builder)) {
    let mut seq = Seq::new();
    build(&mut Builder::whole(&mut seq));
    // A sequence that did not fit must not run as if it were whole.
    if seq.overflow {
        fx.mark_overflow();
    } else {
        fx.push(seq.as_slice());
    }
}

/// [`emit_whole`] as `StepOutcome::then_push`.
#[inline(never)]
fn emit_whole_ordered(fx: &mut Fx, build: impl Fn(&mut Builder)) {
    let mut seq = Seq::new();
    build(&mut Builder::whole(&mut seq));
    if seq.overflow {
        fx.mark_overflow();
    } else {
        fx.then_push(seq.as_slice());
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
