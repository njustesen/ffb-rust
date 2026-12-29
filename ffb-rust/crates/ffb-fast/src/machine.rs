//! The step machine (F6.1): the driver loop of `ffb-engine/src/step/driver.rs`
//! (`drive`, `apply_action`, `apply_effects`, `apply_push_self`, `dispatch`,
//! `dispatch_after_start`, `DriverStepStack::publish`) over the flat [`Stack`].
//!
//! The machine knows no rule. The step kinds come in through [`Steps`]; the machine keeps the
//! engine's order of everything a step asks for:
//!
//! 1. clear the stack, 2. cut the stack to a label, 3. the plain pushes, 4. the plain
//! publishes (the publishing step first, then the stack top down, stopping after the first
//! step that consumes), 5. the ordered pushes and publishes as the step made them, 6. the
//! step's own re-insertion under what it pushed, or its flow (next, wait, repeat, goto).

use crate::counters;
use crate::enums::{Label, ParamKey, StepId};
use crate::stack::{Entry, KeyMasks, Stack, F_CONT, F_RE_PUSHED};

/// The most continuation entries a step has (`stack::F_CONT`).
pub const CONT_MAX: usize = 2;

/// `DriverStepEntry.self_on_stack`: the waiting step is also the stack top (Java
/// `pushCurrentStepOnStack()` with nothing pushed over it).
pub const F_SELF_ON_STACK: u8 = 1 << 2;

/// `StepAction`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    Next,
    /// Wait for a command.
    Continue,
    /// Stay current; `start` runs again.
    Repeat,
    Goto(Label),
    /// Next step, and hand it the command this step was given.
    NextAndRepeat,
    GotoAndRepeat(Label),
    /// The step met a rule path that is not ported (no engine counterpart). The machine halts
    /// with `Halt::Unported`; what the step changed before is not undone, so the caller drops
    /// this machine and its context.
    Unported,
}

/// A published step parameter: the key and a small value. Values that do not fit (lists,
/// injury results) live in the state and the value is their index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Param {
    pub key: ParamKey,
    pub v: i32,
}

/// What a step did with a parameter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recv {
    /// Not consumed (stored or ignored): the parameter goes on down the stack.
    Pass,
    /// Java `consume()`: delivery stops after this step.
    Consumed,
    /// The step kind is not ported and may take this key: the machine halts.
    Unknown,
    /// (m37 r15) Not consumed, and not held: the entry's payload is full. The publish walk
    /// hands the parameter to [`Steps::set_param_cont`] with the entry and its continuation
    /// (`stack::F_CONT`, right below the entry; made empty there when it has none). Answered
    /// only to the walk over the stack; anywhere else it halts as [`Recv::Unknown`].
    Spill,
}

/// (m37 r15) The most entries of one publish that answer [`Recv::Spill`]; one more halts.
const SPILLS: usize = 2;

pub const FX_ENTRIES: usize = 128;
pub const FX_OPS: usize = 24;

#[derive(Clone, Copy)]
enum Op {
    /// `masks`: the takers of every key among the entries (`Stack::push_masked`), when the
    /// sequence came with them.
    Push { at: u16, len: u16, ordered: bool, masks: Option<&'static KeyMasks> },
    Publish { p: Param, ordered: bool },
}

/// What one step execution asks of the stack (`StepOutcome` without its flow).
pub struct Fx {
    clear_stack: bool,
    cleanup: Label,
    push_self: bool,
    overflow: bool,
    n_entries: u16,
    n_ops: u16,
    n_cont: u8,
    entries: [Entry; FX_ENTRIES],
    ops: [Op; FX_OPS],
    cont: [Entry; CONT_MAX],
}

impl Fx {
    pub const fn new() -> Fx {
        Fx {
            clear_stack: false,
            cleanup: Label::None,
            push_self: false,
            overflow: false,
            n_entries: 0,
            n_ops: 0,
            n_cont: 0,
            entries: [Entry::new(StepId::NoOp); FX_ENTRIES],
            ops: [Op::Push { at: 0, len: 0, ordered: false, masks: None }; FX_OPS],
            cont: [Entry::new(StepId::NoOp); CONT_MAX],
        }
    }

    fn reset(&mut self) {
        self.clear_stack = false;
        self.cleanup = Label::None;
        self.push_self = false;
        self.overflow = false;
        self.n_entries = 0;
        self.n_ops = 0;
        self.n_cont = 0;
    }

    /// (m37 r14) The continuation entries of the running step (`stack::F_CONT`), as the
    /// machine took them off the stack, the one that was on top first. The step may change
    /// them ([`Fx::set_conts`]); the machine puts back what is here when the step stays
    /// current (a wait or a repeat) or goes back on the stack under what it pushed, and drops
    /// it otherwise.
    #[inline]
    pub fn conts(&self) -> &[Entry] {
        &self.cont[..self.n_cont as usize]
    }

    /// Replaces the continuation entries (at most [`CONT_MAX`]; each gets `F_CONT`).
    pub fn set_conts(&mut self, c: &[Entry]) {
        let n = c.len().min(CONT_MAX);
        if c.len() > CONT_MAX {
            self.overflow = true;
        }
        for (d, s) in self.cont[..n].iter_mut().zip(c) {
            *d = *s;
            d.flags |= F_CONT;
        }
        self.n_cont = n as u8;
    }

    /// Forgets everything asked so far (what the machine does before every step): for a caller
    /// that runs a generator or a step by hand.
    pub fn clear(&mut self) {
        self.reset();
    }

    /// Nothing was asked since the reset: no clear, cut, push, publish or re-insertion, and
    /// no overflow.
    #[inline]
    fn untouched(&self) -> bool {
        self.n_ops == 0 && !self.clear_stack && !self.push_self && !self.overflow && self.cleanup as u8 == Label::None as u8
    }

    fn op(&mut self, op: Op) {
        if self.n_ops as usize == FX_OPS {
            self.overflow = true;
        } else {
            self.ops[self.n_ops as usize] = op;
            self.n_ops += 1;
        }
    }

    fn seq(&mut self, seq: &[Entry], ordered: bool, masks: Option<&'static KeyMasks>) -> &mut [Entry] {
        let at = self.n_entries as usize;
        if at + seq.len() > FX_ENTRIES {
            self.overflow = true;
            return &mut self.entries[0..0];
        }
        self.entries[at..at + seq.len()].copy_from_slice(seq);
        self.n_entries += seq.len() as u16;
        self.op(Op::Push { at: at as u16, len: seq.len() as u16, ordered, masks });
        &mut self.entries[at..at + seq.len()]
    }

    /// [`Fx::push`] for a sequence that comes with the takers of every key among its entries
    /// (bit `j` of a mask: `seq[seq.len() - 1 - j]`), by the `Steps::takes` of the rule set
    /// that runs the machine. The caller may change the copy's payloads, never a step kind.
    pub fn push_masked(&mut self, seq: &[Entry], masks: &'static KeyMasks) -> &mut [Entry] {
        self.seq(seq, false, Some(masks))
    }

    /// Takes back the push made last (`push` or `then_push`), when the last effect asked for
    /// is that push: a generator that builds its sequence another way after all.
    pub fn unpush(&mut self) {
        if self.n_ops == 0 {
            return;
        }
        if let Op::Push { at, .. } = self.ops[self.n_ops as usize - 1] {
            self.n_entries = at;
            self.n_ops -= 1;
        }
    }

    /// `StepOutcome::with_clear_stack`.
    pub fn clear_stack(&mut self) {
        self.clear_stack = true;
    }

    /// `StepOutcome::with_cleanup_step_stack`.
    pub fn cleanup(&mut self, label: Label) {
        self.cleanup = label;
    }

    /// `StepOutcome::push_self`.
    pub fn push_self(&mut self) {
        self.push_self = true;
    }

    /// Whether the step clears the stack (for the unit tests).
    #[cfg(test)]
    pub fn clears_stack(&self) -> bool {
        self.clear_stack
    }

    /// Whether the step re-pushes itself (for the unit tests).
    #[cfg(test)]
    pub fn pushes_self(&self) -> bool {
        self.push_self
    }

    /// `StepOutcome::push_seq`: the sequence in its own order (first step runs first). The
    /// copy is returned so the caller can fill in parameters.
    pub fn push(&mut self, seq: &[Entry]) -> &mut [Entry] {
        self.seq(seq, false, None)
    }

    /// `StepOutcome::publish`.
    pub fn publish(&mut self, key: ParamKey, v: i32) {
        self.op(Op::Publish { p: Param { key, v }, ordered: false });
    }

    /// `StepOutcome::then_push`.
    pub fn then_push(&mut self, seq: &[Entry]) -> &mut [Entry] {
        self.seq(seq, true, None)
    }

    /// [`Fx::then_push`] for a sequence that comes with the takers of every key among its
    /// entries, as [`Fx::push_masked`].
    pub fn then_push_masked(&mut self, seq: &[Entry], masks: &'static KeyMasks) -> &mut [Entry] {
        self.seq(seq, true, Some(masks))
    }

    /// Every entry pushed so far, in push order.
    pub fn pushed(&self) -> &[Entry] {
        &self.entries[..self.n_entries as usize]
    }

    /// The sequence pushed last, in its own order, with its masks when it came with them: for
    /// a caller that runs a generator by hand and pushes the result itself (`fastpath.rs`).
    pub fn last_push(&self) -> Option<(&[Entry], Option<&'static KeyMasks>)> {
        self.ops[..self.n_ops as usize].iter().rev().find_map(|op| match *op {
            Op::Push { at, len, masks, .. } => Some((&self.entries[at as usize..(at + len) as usize], masks)),
            _ => None,
        })
    }

    /// The `n`-th parameter published so far (`publish` and `then_publish`), in call order.
    pub fn published(&self, n: usize) -> Option<Param> {
        self.ops[..self.n_ops as usize]
            .iter()
            .filter_map(|op| match *op {
                Op::Publish { p, .. } => Some(p),
                _ => None,
            })
            .nth(n)
    }

    /// The last parameter published so far.
    pub fn last_published(&self) -> Option<Param> {
        self.ops[..self.n_ops as usize].iter().rev().find_map(|op| match *op {
            Op::Publish { p, .. } => Some(p),
            _ => None,
        })
    }

    /// The number of operations so far (pushes and publishes).
    pub fn ops_len(&self) -> usize {
        self.n_ops as usize
    }

    /// A sequence did not fit its builder: the machine halts with `Halt::Overflow`.
    pub fn mark_overflow(&mut self) {
        self.overflow = true;
    }

    /// `StepOutcome::then_publish`.
    pub fn then_publish(&mut self, key: ParamKey, v: i32) {
        self.op(Op::Publish { p: Param { key, v }, ordered: true });
    }
}

impl Default for Fx {
    fn default() -> Self {
        Fx::new()
    }
}

/// The step kinds of a rule set, as the machine calls them.
pub trait Steps {
    /// What the steps work on (position, dice, recorder).
    type Ctx;
    /// A command from a coach.
    type Action: Copy;

    /// Whether the kind is ported. An unported kind halts the machine when it is to run.
    fn ported(step: StepId) -> bool;
    /// `Step::start`.
    fn start(ctx: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> Flow;
    /// `Step::handle_command`.
    fn command(ctx: &mut Self::Ctx, e: &mut Entry, a: &Self::Action, fx: &mut Fx) -> Flow;
    /// `Step::set_parameter` + `set_parameter_in_game` + `consumes_parameter`.
    fn set_param(ctx: &mut Self::Ctx, e: &mut Entry, p: &Param) -> Recv;
    /// (m37 r15) The parameter an entry not yet started answered [`Recv::Spill`] for, with
    /// that entry and its continuation entry (the payload words it does not hold). `Pass` or
    /// `Unknown`.
    #[inline]
    fn set_param_cont(_ctx: &mut Self::Ctx, _e: &mut Entry, _cont: &mut Entry, _p: &Param) -> Recv {
        Recv::Unknown
    }
    /// Whether `set_param` of a step of this kind can change the entry or answer anything but
    /// `Recv::Pass` for this key, whatever the context. `false` lets the publish walk leave the
    /// call out, so it must never be wrong; `true` is always right.
    #[inline]
    fn takes(_step: StepId, _key: ParamKey) -> bool {
        true
    }
    /// A whole command answered without the step machine (`fastpath.rs`): `Some(halt)` when
    /// the rule set took the command and left machine and context exactly as
    /// [`Machine::apply_generic`] would have; `None` (nothing changed) for the machine to run.
    #[inline]
    fn shortcut(_m: &mut Machine<Self::Action>, _ctx: &mut Self::Ctx, _a: &Self::Action) -> Option<Halt> {
        None
    }
    /// The rest of a run, or a stretch of it, answered without the step machine
    /// (`fastpath.rs`): asked by [`Machine::apply`] before a step starts (`e`, taken off the
    /// stack, no command on its way). See [`Tail`]. [`Machine::run`] and
    /// [`Machine::apply_generic`] never ask.
    #[inline]
    fn tail(_m: &mut Machine<Self::Action>, _ctx: &mut Self::Ctx, _e: &Entry) -> Tail {
        Tail::No
    }
    /// What the engine driver does when a sequence is pushed (a pass sequence resets the pass
    /// state).
    fn on_push(ctx: &mut Self::Ctx, seq: &[Entry]);
    /// `Game::is_finished`.
    fn finished(ctx: &Self::Ctx) -> bool;
    /// (12-29) The main-stream dice drawn so far, for the debug check of
    /// [`Machine::apply`]: a command refused after a die (0 here: no check).
    #[inline]
    fn dice_drawn(_ctx: &Self::Ctx) -> u64 {
        0
    }
}

/// The answer of `Steps::tail`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tail {
    /// Nothing changed: the machine starts the step.
    No,
    /// Machine and context are exactly what [`Machine::run`] would have left from here: at a
    /// decision.
    Decision,
    /// Machine and context are exactly what [`Machine::run`] has at a later point of the same
    /// run, about to start the step left as the current one (`Machine::resume_at`), which it
    /// reaches without a halt.
    Moved,
}

/// Why the machine stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Halt {
    /// A step waits for a command.
    Decision,
    /// The stack ran empty.
    Empty,
    /// The game is finished; the stack was dropped.
    Finished,
    /// This step kind is to run, or may take a published parameter, and is not ported.
    Unported(StepId),
    /// A fixed buffer is full (stack or effects). A defect of the caps, never a game state.
    Overflow,
}

#[derive(Clone, Copy)]
pub struct Machine<A: Copy> {
    pub stack: Stack,
    current: Option<Entry>,
    waiting: bool,
    forwarded: Option<A>,
    /// Gotos to a label nobody carried (the engine logs a driver error and goes on).
    pub bad_gotos: u16,
}

impl<A: Copy> Machine<A> {
    pub const fn new() -> Machine<A> {
        Machine { stack: Stack::new(), current: None, waiting: false, forwarded: None, bad_gotos: 0 }
    }

    /// A machine at a decision: `current` waits for a command over `stack`.
    pub fn at_decision(stack: Stack, current: Entry) -> Machine<A> {
        Machine { stack, current: Some(current), waiting: true, forwarded: None, bad_gotos: 0 }
    }

    /// Makes this machine equal to `o` (a fork into a machine the caller already holds): the
    /// same as `*self = *o`, but of the stack only the entries `o` holds are copied.
    #[inline]
    pub fn copy_from(&mut self, o: &Machine<A>) {
        self.stack.copy_from(&o.stack);
        self.current = o.current;
        self.waiting = o.waiting;
        self.forwarded = o.forwarded;
        self.bad_gotos = o.bad_gotos;
    }

    /// The step that waits for a command or is about to run.
    pub fn current(&self) -> Option<&Entry> {
        self.current.as_ref()
    }

    pub fn is_waiting(&self) -> bool {
        self.current.is_some() && self.waiting
    }

    /// The command on its way to the next step, if any.
    #[inline]
    pub fn forwarded(&self) -> Option<&A> {
        self.forwarded.as_ref()
    }

    /// Leaves the machine at a decision: `current` waits for a command over the stack as it
    /// is. For a shortcut (`Steps::shortcut`), which must leave what the machine would have.
    #[inline]
    pub fn wait_at(&mut self, current: Entry) {
        self.current = Some(current);
        self.waiting = true;
    }

    /// Leaves the machine about to start `e` (as [`Machine::run`] holds a step it took off the
    /// stack). For the check of a `Steps::tail`.
    #[inline]
    pub fn resume_at(&mut self, e: Entry) {
        self.current = Some(e);
        self.waiting = false;
    }

    /// `DriverGameState::apply_action`: hand the command to the waiting step, then drive. The
    /// rule set may answer a whole command itself (`Steps::shortcut`), or the rest of the run
    /// from some step on (`Steps::tail`).
    #[inline]
    pub fn apply<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, a: A, fx: &mut Fx) -> Halt {
        if let Some(h) = R::shortcut(self, ctx, &a) {
            counters::add(counters::APPLIES, 1);
            return h;
        }
        counters::add(counters::APPLIES, 1);
        self.stack.set_mark(0);
        let t0 = counters::now();
        let h = self.apply_command::<R, true>(ctx, a, fx);
        counters::lap(counters::NS_APPLY, t0);
        h
    }

    /// [`Machine::apply`] by the step machine alone: the reference of every shortcut and tail.
    #[inline]
    pub fn apply_generic<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, a: A, fx: &mut Fx) -> Halt {
        counters::add(counters::APPLIES, 1);
        // What a shortcut knew of the stack (`Stack::mark`) is not carried across the machine.
        self.stack.set_mark(0);
        let t0 = counters::now();
        let h = self.apply_command::<R, false>(ctx, a, fx);
        counters::lap(counters::NS_APPLY, t0);
        h
    }

    /// (m37 r14) Takes the continuation entries of `e` (`stack::F_CONT`, of its kind, on top
    /// of the stack) into `fx`.
    #[inline]
    fn take_conts(&mut self, e: &Entry, fx: &mut Fx) {
        while let Some(t) = self.stack.peek() {
            if t.flags & F_CONT == 0 || t.step != e.step || fx.n_cont as usize == CONT_MAX {
                break;
            }
            if let Some(t) = self.stack.pop() {
                fx.cont[fx.n_cont as usize] = t;
                fx.n_cont += 1;
            }
        }
    }

    /// Puts the continuation entries `fx` holds on the stack at `at`, so that the one first in
    /// `fx` ends highest.
    fn put_conts(&mut self, at: usize, fx: &Fx) -> Result<(), Halt> {
        for c in fx.conts() {
            if !self.stack.insert(at, *c) {
                return Err(Halt::Overflow);
            }
        }
        Ok(())
    }

    /// The number of continuation entries on top of the stack (for the bridge, which leaves
    /// them out of its comparisons).
    pub fn conts_on_top(&self) -> usize {
        self.stack.entries().iter().rev().take_while(|t| t.flags & F_CONT != 0).count()
    }

    fn apply_command<R: Steps<Action = A>, const TAIL: bool>(&mut self, ctx: &mut R::Ctx, a: A, fx: &mut Fx) -> Halt {
        let Some(mut e) = self.current.take() else { return Halt::Empty };
        fx.reset();
        self.take_conts(&e, fx);
        counters::add(counters::STEPS, 1);
        let t0 = counters::now();
        #[cfg(debug_assertions)]
        let drawn = R::dice_drawn(ctx);
        let flow = R::command(ctx, &mut e, &a, fx);
        counters::lap_kind(e.step as usize, t0);
        // (12-29) A command the step refuses is refused at the decision (a class-d site of
        // docs/fast/UNPORTED_SITES.md), before any die: a refusal after the command drew one
        // is a post-die site (the trials' early stop would accept the command at that die).
        // The MoveDodge site of m37 was one; this finds the next in every debug run.
        #[cfg(debug_assertions)]
        debug_assert!(
            !(flow == Flow::Unported && R::dice_drawn(ctx) != drawn),
            "{:?}: a command refused after it drew a die (a post-die site classed d)",
            e.step
        );
        if let Err(h) = self.finish::<R>(ctx, e, flow, Some(&a), fx) {
            return h;
        }
        self.run_with::<R, TAIL>(ctx, fx)
    }

    /// `DriverGameState::drive`, by the step machine alone.
    pub fn run<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, fx: &mut Fx) -> Halt {
        self.run_with::<R, false>(ctx, fx)
    }

    /// [`Machine::run`] that asks the rule set for tails, as [`Machine::apply`] does.
    pub fn run_tailed<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, fx: &mut Fx) -> Halt {
        self.run_with::<R, true>(ctx, fx)
    }

    /// [`Machine::run`]; with `TAIL` the rule set is asked for the rest of the run before every
    /// step that starts without a command (`Steps::tail`).
    fn run_with<R: Steps<Action = A>, const TAIL: bool>(&mut self, ctx: &mut R::Ctx, fx: &mut Fx) -> Halt {
        loop {
            if R::finished(ctx) {
                self.stack.clear();
                self.current = None;
                self.waiting = false;
                return Halt::Finished;
            }
            if self.current.is_some() && self.waiting {
                return Halt::Decision;
            }
            let mut e = match self.current.take() {
                Some(e) => e,
                None => match self.stack.pop() {
                    // (m37 r15) A continuation whose owner left the stack before it (a goto or
                    // a cleanup over the owner alone): it goes with nothing to run.
                    Some(e) if e.flags & F_CONT != 0 => continue,
                    Some(e) => e,
                    None => {
                        self.waiting = false;
                        return Halt::Empty;
                    }
                },
            };
            if TAIL && self.forwarded.is_none() {
                match R::tail(self, ctx, &e) {
                    Tail::No => {}
                    Tail::Decision => return Halt::Decision,
                    Tail::Moved => continue,
                }
            }
            if !R::ported(e.step) {
                let step = e.step;
                self.current = Some(e);
                return Halt::Unported(step);
            }
            fx.reset();
            self.take_conts(&e, fx);
            counters::add(counters::STEPS, 1);
            // A forwarded command is rare: the common step moves no command at all.
            let done = if self.forwarded.is_some() {
                let cmd = self.forwarded.take();
                let flow = match &cmd {
                    Some(a) => R::command(ctx, &mut e, a, fx),
                    None => R::start(ctx, &mut e, fx),
                };
                self.finish::<R>(ctx, e, flow, cmd.as_ref(), fx)
            } else {
                let t0 = counters::now();
                let flow = R::start(ctx, &mut e, fx);
                counters::lap_kind(e.step as usize, t0);
                if flow == Flow::Next && fx.untouched() {
                    // The common step: it asked nothing of the stack and goes on. What
                    // `finish` does then is this and no more (no effect to apply, no
                    // re-insertion, the entry dropped).
                    self.waiting = false;
                    counters::add(counters::PLAIN_STEPS, 1);
                    continue;
                }
                self.finish::<R>(ctx, e, flow, None, fx)
            };
            if let Err(h) = done {
                return h;
            }
            if self.waiting {
                return Halt::Decision;
            }
        }
    }

    /// `apply_effects`, then the re-insertion or the flow. `cmd` is the command the step was
    /// given, if it ran on one.
    #[inline]
    fn finish<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, e: Entry, flow: Flow, cmd: Option<&A>, fx: &mut Fx) -> Result<(), Halt> {
        let t0 = counters::now();
        let r = self.finish_step::<R>(ctx, e, flow, cmd, fx);
        counters::lap(counters::NS_FINISH, t0);
        r
    }

    fn finish_step<R: Steps<Action = A>>(
        &mut self,
        ctx: &mut R::Ctx,
        mut e: Entry,
        flow: Flow,
        cmd: Option<&A>,
        fx: &mut Fx,
    ) -> Result<(), Halt> {
        if fx.overflow {
            return Err(Halt::Overflow);
        }
        if flow == Flow::Unported {
            let step = e.step;
            self.current = Some(e);
            return Err(Halt::Unported(step));
        }
        let pushed_len = self.apply_effects::<R>(ctx, &mut e, fx)?;
        let waits_on_stack = if flow == Flow::Continue {
            let w = fx.push_self && pushed_len == 0;
            if w {
                e.flags |= F_SELF_ON_STACK;
            }
            w
        } else {
            e.flags &= !F_SELF_ON_STACK;
            false
        };
        if fx.push_self && !waits_on_stack {
            // `apply_push_self`: under the plain pushes of this outcome; the flow is dropped.
            e.flags |= F_RE_PUSHED;
            let at = self.stack.len().saturating_sub(pushed_len);
            // Its continuation entries go under it.
            self.put_conts(at, fx)?;
            if !self.stack.insert(at + fx.conts().len(), e) {
                return Err(Halt::Overflow);
            }
            self.waiting = false;
            return Ok(());
        }
        if fx.n_cont > 0 {
            if waits_on_stack {
                // The waiting step is also the stack top: no continuation can sit on top.
                debug_assert!(false, "{:?}: continuation entries with the step on the stack", e.step);
                self.current = Some(e);
                return Err(Halt::Unported(e.step));
            }
            if matches!(flow, Flow::Continue | Flow::Repeat) {
                let n = self.stack.len();
                self.put_conts(n, fx)?;
            }
        }
        self.waiting = flow == Flow::Continue;
        match flow {
            Flow::Next => {}
            Flow::Continue | Flow::Repeat => self.current = Some(e),
            Flow::Goto(l) => self.goto(l),
            Flow::NextAndRepeat => {
                // From `start` there is no command to forward: a plain next step.
                if let Some(a) = cmd {
                    self.forwarded = Some(*a);
                }
            }
            Flow::GotoAndRepeat(l) => {
                self.goto(l);
                if let Some(a) = cmd {
                    self.forwarded = Some(*a);
                }
            }
            // Returned above.
            Flow::Unported => {}
        }
        Ok(())
    }

    fn goto(&mut self, l: Label) {
        if !self.stack.goto_label(l) {
            self.bad_gotos = self.bad_gotos.saturating_add(1);
        }
    }

    /// The length of the plain pushes (what `apply_push_self` goes under).
    fn apply_effects<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, e: &mut Entry, fx: &Fx) -> Result<usize, Halt> {
        if fx.clear_stack {
            self.stack.clear();
        }
        self.stack.cleanup(fx.cleanup);
        let ops = &fx.ops[..fx.n_ops as usize];
        let mut pushed_len = 0;
        for op in ops {
            if let Op::Push { at, len, ordered: false, masks } = *op {
                self.push_seq::<R>(ctx, &fx.entries[at as usize..(at + len) as usize], masks)?;
                pushed_len += len as usize;
            }
        }
        for op in ops {
            if let Op::Publish { p, ordered: false } = *op {
                self.publish::<R>(ctx, e, &p)?;
            }
        }
        for op in ops {
            match *op {
                Op::Push { at, len, ordered: true, masks } => {
                    self.push_seq::<R>(ctx, &fx.entries[at as usize..(at + len) as usize], masks)?
                }
                Op::Publish { p, ordered: true } => self.publish::<R>(ctx, e, &p)?,
                _ => {}
            }
        }
        Ok(pushed_len)
    }

    fn push_seq<R: Steps<Action = A>>(
        &mut self,
        ctx: &mut R::Ctx,
        seq: &[Entry],
        masks: Option<&'static KeyMasks>,
    ) -> Result<(), Halt> {
        R::on_push(ctx, seq);
        counters::add(counters::ENTRIES, seq.len() as u64);
        let t0 = counters::now();
        let pushed = match masks {
            Some(masks) => self.stack.push_masked(seq, masks),
            None => self.stack.push_sequence(seq),
        };
        counters::lap(counters::NS_PUSH, t0);
        if pushed {
            Ok(())
        } else {
            Err(Halt::Overflow)
        }
    }

    /// `set_param` on one entry, left out when the kind does not take the key (`Steps::takes`):
    /// the call would change nothing and pass. A build with debug assertions makes the call on
    /// a copy and holds it to that.
    #[inline]
    fn deliver<R: Steps<Action = A>>(ctx: &mut R::Ctx, entry: &mut Entry, p: &Param) -> Recv {
        if R::takes(entry.step, p.key) {
            return R::set_param(ctx, entry, p);
        }
        #[cfg(debug_assertions)]
        {
            let mut copy = *entry;
            let r = R::set_param(ctx, &mut copy, p);
            assert!(r == Recv::Pass && copy == *entry, "{:?} acts on {:?}, which `Steps::takes` denies", entry.step, p.key);
        }
        Recv::Pass
    }

    /// Java `AbstractStep.publishParameter`: the publishing step first, then
    /// `DriverStepStack::publish`: top down; the walk stops after a consuming step. When the
    /// publishing step itself consumed, the top stack step still receives the parameter.
    fn publish<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, e: &mut Entry, p: &Param) -> Result<(), Halt> {
        counters::add(counters::PUBLISHES, 1);
        let t0 = counters::now();
        let r = self.publish_walk::<R>(ctx, e, p);
        counters::lap(counters::NS_PUBLISH, t0);
        r
    }

    fn publish_walk<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, e: &mut Entry, p: &Param) -> Result<(), Halt> {
        let consumed = match Self::deliver::<R>(ctx, e, p) {
            Recv::Pass => false,
            Recv::Consumed => true,
            Recv::Unknown | Recv::Spill => return Err(Halt::Unported(e.step)),
        };
        // Counted in locals and added once, so the walk carries no shared write.
        let mut called = R::takes(e.step, p.key) as u64;
        if consumed {
            // The top entry and no further.
            if let Some(top) = self.stack.entries_mut().last_mut().filter(|t| t.flags & F_CONT == 0) {
                called += R::takes(top.step, p.key) as u64;
                if let Recv::Unknown | Recv::Spill = Self::deliver::<R>(ctx, top, p) {
                    return Err(Halt::Unported(top.step));
                }
            }
            counters::add(counters::SET_PARAM, called);
            counters::publish_of(p.key as usize, called, 1);
            return Ok(());
        }
        // The walk: an entry that does not take the key passes the parameter on unchanged, so
        // only the takers are visited (`Stack::walk_takers`), top down, to the first that
        // consumes. A build with debug assertions holds every other entry to that first.
        #[cfg(debug_assertions)]
        for entry in self.stack.entries_mut().iter_mut() {
            if !R::takes(entry.step, p.key) && entry.flags & F_CONT == 0 {
                let _ = Self::deliver::<R>(ctx, entry, p);
            }
        }
        let mut unknown = None;
        let mut spilled = [None; SPILLS];
        let mut n_spilled = 0;
        let asked = self.stack.walk_takers(
            p.key,
            |step| R::takes(step, p.key),
            |entry| {
                called += 1;
                // A continuation entry receives nothing (`stack::F_CONT`).
                if entry.flags & F_CONT != 0 {
                    return false;
                }
                match R::set_param(ctx, entry, p) {
                    Recv::Pass => false,
                    Recv::Consumed => true,
                    Recv::Spill if n_spilled < SPILLS => {
                        spilled[n_spilled] = Some(*entry);
                        n_spilled += 1;
                        false
                    }
                    Recv::Unknown | Recv::Spill => {
                        unknown = Some(entry.step);
                        true
                    }
                }
            },
        );
        counters::add(counters::SET_PARAM, called);
        counters::add(counters::SKIPPED, asked as u64);
        counters::publish_of(p.key as usize, called, asked as u64);
        if let Some(step) = unknown {
            return Err(Halt::Unported(step));
        }
        for owner in spilled[..n_spilled].iter().flatten() {
            self.spill::<R>(ctx, owner, p)?;
        }
        Ok(())
    }

    /// The walk of a parameter `e` publishes (for the unit tests).
    #[cfg(test)]
    pub fn publish_for_test<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, e: &mut Entry, p: &Param) -> Result<(), Halt> {
        self.publish_walk::<R>(ctx, e, p)
    }

    /// (m37 r15) [`Recv::Spill`]: the entry `owner` (as it answered; the highest equal one, the
    /// walk's first) gets `p` with its continuation entry, which is made right below it when
    /// there is none.
    #[cold]
    fn spill<R: Steps<Action = A>>(&mut self, ctx: &mut R::Ctx, owner: &Entry, p: &Param) -> Result<(), Halt> {
        let es = self.stack.entries();
        let Some(k) = es.iter().rposition(|t| t == owner) else { return Err(Halt::Unported(owner.step)) };
        let has = k > 0 && es[k - 1].flags & F_CONT != 0 && es[k - 1].step == owner.step;
        let k = if has {
            k
        } else {
            let mut c = Entry::new(owner.step);
            c.flags |= F_CONT;
            if !self.stack.insert(k, c) {
                return Err(Halt::Overflow);
            }
            k + 1
        };
        let es = self.stack.entries_mut();
        let (lo, hi) = es.split_at_mut(k);
        match R::set_param_cont(ctx, &mut hi[0], &mut lo[k - 1], p) {
            Recv::Pass => Ok(()),
            _ => Err(Halt::Unported(owner.step)),
        }
    }
}

impl<A: Copy> Default for Machine<A> {
    fn default() -> Self {
        Machine::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A toy rule set. Each step kind stands for one driver behaviour; the context logs what ran.
    /// Payload word 0 counts runs; word 1 holds a received `NrOfDice`.
    struct Toy;

    #[derive(Default)]
    struct Ctx {
        log: Vec<String>,
        finished: bool,
        pushes_seen: usize,
    }

    const A: StepId = StepId::InitMoving; // runs, next
    const WAIT: StepId = StepId::Move; // waits; command 1 = next, 2 = next-and-repeat, 3 = goto-and-repeat END
    const GOTO: StepId = StepId::GotoLabel; // goto END_MOVING
    const REP: StepId = StepId::GoForIt; // repeats once, then next
    const PUSHER: StepId = StepId::BlockRoll; // push_self + pushes [A, A] on the first run, next on the second
    const PUB: StepId = StepId::Pass; // publishes NrOfDice(7) then EndTurn(1)
    const EATER: StepId = StepId::EndMoving; // stores NrOfDice, consumes EndTurn
    const SELFEAT: StepId = StepId::EndBlocking; // publishes EndTurn and consumes it itself
    const SWARM: StepId = StepId::Swarming; // start: Continue + push_self, no pushes
    const CLEAR: StepId = StepId::ResetToMove; // clear_stack, push [A]
    const CUT: StepId = StepId::EndKickTeamMate; // cleanup to FALL_DOWN
    const ORD: StepId = StepId::PlaceBall; // then_publish NrOfDice(3), then_push [EATER], then_publish NrOfDice(4)
    const FIN: StepId = StepId::EndGame; // sets finished
    const UNP: StepId = StepId::Foul; // not ported

    impl Steps for Toy {
        type Ctx = Ctx;
        type Action = u8;

        fn ported(step: StepId) -> bool {
            step != UNP
        }

        fn start(ctx: &mut Ctx, e: &mut Entry, fx: &mut Fx) -> Flow {
            ctx.log.push(format!("start {:?}", e.step));
            e.p[0] += 1;
            match e.step {
                WAIT | StepId::MoveDodge => Flow::Continue,
                GOTO => Flow::Goto(Label::END_MOVING),
                REP => {
                    if e.p[0] == 1 {
                        Flow::Repeat
                    } else {
                        Flow::Next
                    }
                }
                PUSHER => {
                    if e.p[0] == 1 {
                        fx.push_self();
                        fx.push(&[Entry::new(A), Entry::new(A)]);
                        // The flow of a re-pushing step is dropped by the driver.
                        Flow::Goto(Label::END)
                    } else {
                        Flow::Next
                    }
                }
                PUB => {
                    fx.publish(ParamKey::NrOfDice, 7);
                    fx.publish(ParamKey::EndTurn, 1);
                    Flow::Next
                }
                SELFEAT => {
                    fx.publish(ParamKey::EndTurn, 1);
                    Flow::Next
                }
                SWARM => {
                    fx.push_self();
                    Flow::Continue
                }
                CLEAR => {
                    fx.clear_stack();
                    fx.push(&[Entry::new(A)]);
                    Flow::Next
                }
                CUT => {
                    fx.cleanup(Label::FALL_DOWN);
                    Flow::Next
                }
                ORD => {
                    fx.then_publish(ParamKey::NrOfDice, 3);
                    fx.then_push(&[Entry::new(EATER)]);
                    fx.then_publish(ParamKey::NrOfDice, 4);
                    Flow::Next
                }
                FIN => {
                    ctx.finished = true;
                    Flow::Next
                }
                StepId::PickUp => Flow::NextAndRepeat,
                _ => Flow::Next,
            }
        }

        fn command(ctx: &mut Ctx, e: &mut Entry, a: &u8, _fx: &mut Fx) -> Flow {
            ctx.log.push(format!("cmd {:?} {a}", e.step));
            match (e.step, *a) {
                (WAIT, 2) => Flow::NextAndRepeat,
                (WAIT, 3) => Flow::GotoAndRepeat(Label::END),
                (WAIT, 4) => Flow::Unported,
                (SWARM, _) => Flow::Next,
                _ => Flow::Next,
            }
        }

        fn set_param(ctx: &mut Ctx, e: &mut Entry, p: &Param) -> Recv {
            ctx.log.push(format!("param {:?} {:?}", e.step, p.key));
            match (e.step, p.key) {
                (UNP, _) => Recv::Unknown,
                (_, ParamKey::NrOfDice) => {
                    e.p[1] = p.v as i16;
                    Recv::Pass
                }
                (EATER, ParamKey::EndTurn) | (SELFEAT, ParamKey::EndTurn) => Recv::Consumed,
                _ => Recv::Pass,
            }
        }

        fn on_push(ctx: &mut Ctx, seq: &[Entry]) {
            ctx.pushes_seen += seq.len();
        }

        fn finished(ctx: &Ctx) -> bool {
            ctx.finished
        }
    }

    fn machine(seq: &[Entry]) -> (Machine<u8>, Ctx, Box<Fx>) {
        let mut m = Machine::new();
        assert!(m.stack.push_sequence(seq));
        (m, Ctx::default(), Box::new(Fx::new()))
    }

    fn starts(ctx: &Ctx) -> Vec<String> {
        ctx.log.iter().filter(|l| !l.starts_with("param")).cloned().collect()
    }

    #[test]
    fn steps_run_in_sequence_order_until_the_stack_is_empty() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(A), Entry::new(StepId::NoOp), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start InitMoving", "start NoOp", "start InitMoving"]);
    }

    #[test]
    fn a_waiting_step_stops_the_machine_and_takes_the_command() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(WAIT), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        assert!(m.is_waiting());
        assert_eq!(m.current().unwrap().step, WAIT);
        // Driving again without a command changes nothing.
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        assert_eq!(m.apply::<Toy>(&mut ctx, 1, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start Move", "cmd Move 1", "start InitMoving"]);
    }

    #[test]
    fn next_and_repeat_hands_the_command_to_the_next_step() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(WAIT), Entry::new(A), Entry::new(A)]);
        m.run::<Toy>(&mut ctx, &mut fx);
        assert_eq!(m.apply::<Toy>(&mut ctx, 2, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start Move", "cmd Move 2", "cmd InitMoving 2", "start InitMoving"]);
    }

    #[test]
    fn next_and_repeat_from_start_is_a_plain_next() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(StepId::PickUp), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start PickUp", "start InitMoving"]);
    }

    #[test]
    fn goto_and_repeat_jumps_and_forwards() {
        let (mut m, mut ctx, mut fx) =
            machine(&[Entry::new(WAIT), Entry::new(A), Entry::labelled(StepId::NoOp, Label::END)]);
        m.run::<Toy>(&mut ctx, &mut fx);
        assert_eq!(m.apply::<Toy>(&mut ctx, 3, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start Move", "cmd Move 3", "cmd NoOp 3"]);
    }

    #[test]
    fn goto_skips_to_the_label() {
        let (mut m, mut ctx, mut fx) =
            machine(&[Entry::new(GOTO), Entry::new(A), Entry::labelled(StepId::NoOp, Label::END_MOVING)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start GotoLabel", "start NoOp"]);
        assert_eq!(m.bad_gotos, 0);
    }

    #[test]
    fn a_goto_to_a_missing_label_drains_the_stack_and_is_counted() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(GOTO), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start GotoLabel"]);
        assert_eq!(m.bad_gotos, 1);
    }

    #[test]
    fn repeat_runs_start_again_on_the_same_entry() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(REP), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start GoForIt", "start GoForIt", "start InitMoving"]);
    }

    #[test]
    fn push_self_resumes_the_same_entry_under_what_it_pushed_and_drops_its_flow() {
        let (mut m, mut ctx, mut fx) =
            machine(&[Entry::new(PUSHER), Entry::new(StepId::NoOp), Entry::labelled(StepId::NoOp, Label::END)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(
            starts(&ctx),
            ["start BlockRoll", "start InitMoving", "start InitMoving", "start BlockRoll", "start NoOp", "start NoOp"]
        );
        assert_eq!(ctx.pushes_seen, 2);
    }

    #[test]
    fn the_re_pushed_entry_carries_its_fields_and_the_flag() {
        // One execution by hand, to look at the stack before the pushed steps run.
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(PUSHER)]);
        let mut e = m.stack.pop().unwrap();
        fx.reset();
        let flow = Toy::start(&mut ctx, &mut e, &mut fx);
        m.finish::<Toy>(&mut ctx, e, flow, None, &mut fx).unwrap();
        let bottom = m.stack.entries()[0];
        assert_eq!(bottom.step, PUSHER);
        assert_eq!(bottom.p[0], 1);
        assert_ne!(bottom.flags & F_RE_PUSHED, 0);
        assert_eq!(m.stack.len(), 3);
    }

    #[test]
    fn a_publish_reaches_the_publisher_then_the_stack_top_down_and_stops_after_the_consumer() {
        let (mut m, mut ctx, mut fx) =
            machine(&[Entry::new(PUB), Entry::new(WAIT), Entry::new(EATER), Entry::new(StepId::MoveDodge)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        let params: Vec<&str> = ctx.log.iter().filter(|l| l.starts_with("param")).map(|s| s.as_str()).collect();
        assert_eq!(
            params,
            [
                "param Pass NrOfDice",
                "param Move NrOfDice",
                "param EndMoving NrOfDice",
                "param MoveDodge NrOfDice",
                "param Pass EndTurn",
                "param Move EndTurn",
                "param EndMoving EndTurn",
            ]
        );
        // The stored value is on the stack entries (the waiting step was popped after delivery).
        assert_eq!(m.current().unwrap().p[1], 7);
        assert_eq!(m.stack.entries()[1].p[1], 7);
        assert_eq!(m.stack.entries()[0].p[1], 7);
    }

    #[test]
    fn a_publisher_that_consumes_its_own_parameter_still_reaches_the_top_stack_step() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(SELFEAT), Entry::new(A), Entry::new(A)]);
        m.run::<Toy>(&mut ctx, &mut fx);
        let params: Vec<&str> = ctx.log.iter().filter(|l| l.starts_with("param")).map(|s| s.as_str()).collect();
        assert_eq!(params, ["param EndBlocking EndTurn", "param InitMoving EndTurn"]);
    }

    #[test]
    fn continue_with_push_self_and_no_push_waits_as_the_stack_top() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(SWARM), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        assert_ne!(m.current().unwrap().flags & F_SELF_ON_STACK, 0);
        assert_eq!(m.stack.len(), 1);
        assert_eq!(m.apply::<Toy>(&mut ctx, 1, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start Swarming", "cmd Swarming 1", "start InitMoving"]);
    }

    #[test]
    fn clear_then_push_leaves_only_the_pushed_sequence() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(CLEAR), Entry::new(StepId::NoOp), Entry::new(StepId::NoOp)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start ResetToMove", "start InitMoving"]);
    }

    #[test]
    fn cleanup_cuts_to_the_label_before_the_next_step() {
        let (mut m, mut ctx, mut fx) = machine(&[
            Entry::new(CUT),
            Entry::new(A),
            Entry::labelled(StepId::NoOp, Label::FALL_DOWN),
            Entry::new(A),
        ]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Empty);
        assert_eq!(starts(&ctx), ["start EndKickTeamMate", "start NoOp", "start InitMoving"]);
    }

    #[test]
    fn ordered_effects_keep_the_order_the_step_made_them() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(ORD), Entry::new(WAIT)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        // The pushed EATER was not there for the first publish and got the second.
        let params: Vec<&str> = ctx.log.iter().filter(|l| l.starts_with("param")).map(|s| s.as_str()).collect();
        assert_eq!(
            params,
            [
                "param PlaceBall NrOfDice",
                "param Move NrOfDice",
                "param PlaceBall NrOfDice",
                "param EndMoving NrOfDice",
                "param Move NrOfDice",
            ]
        );
        assert_eq!(starts(&ctx), ["start PlaceBall", "start EndMoving", "start Move"]);
        assert_eq!(m.current().unwrap().p[1], 4);
    }

    #[test]
    fn a_finished_game_drops_the_stack() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(FIN), Entry::new(A), Entry::new(WAIT)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Finished);
        assert!(m.stack.is_empty());
        assert!(m.current().is_none());
        assert_eq!(starts(&ctx), ["start EndGame"]);
    }

    #[test]
    fn an_unported_step_halts_before_it_runs_and_when_a_parameter_reaches_it() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(A), Entry::new(UNP)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Unported(UNP));
        assert_eq!(starts(&ctx), ["start InitMoving"]);
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(PUB), Entry::new(UNP)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Unported(UNP));
    }

    /// A ported step that meets an unported path halts the machine at itself; nothing below it
    /// runs.
    #[test]
    fn a_step_that_reports_an_unported_path_halts_the_machine() {
        let (mut m, mut ctx, mut fx) = machine(&[Entry::new(WAIT), Entry::new(A)]);
        assert_eq!(m.run::<Toy>(&mut ctx, &mut fx), Halt::Decision);
        assert_eq!(m.apply::<Toy>(&mut ctx, 4, &mut fx), Halt::Unported(WAIT));
        assert_eq!(m.current().map(|e| e.step), Some(WAIT));
        assert_eq!(m.stack.len(), 1);
        assert!(starts(&ctx).iter().all(|s| s != "start InitMoving"));
    }

    #[test]
    fn too_many_effects_halt_with_overflow() {
        let mut fx = Fx::new();
        for _ in 0..FX_OPS + 1 {
            fx.publish(ParamKey::EndTurn, 1);
        }
        assert!(fx.overflow);
        let mut fx = Fx::new();
        let big = [Entry::new(A); FX_ENTRIES];
        fx.push(&big);
        assert!(!fx.overflow);
        assert!(fx.push(&big[..1]).is_empty());
        assert!(fx.overflow);
    }
}
