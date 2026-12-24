//! Work counters for tuning (feature `counters`, off by default). With the feature off every
//! function here is empty and inlined away: the hot path carries nothing.
//!
//! The counters are process-wide (one benchmark thread reads them); they are never state of a
//! game and no rule reads them. They are written by a plain load and store, not an atomic add
//! (a locked add costs more than a small step): with several threads counts are lost, which
//! only the benchmark would see, and it runs on one thread.
//!
//! The clock ([`now`]) is the processor's time stamp counter on x86-64 (`_rdtsc`, the one
//! `unsafe` call of this file, compiled only with the feature): a reading costs a few
//! nanoseconds and resolves single cycles, where the system clock of Windows costs more than
//! a step and resolves 100 ns. Its unit is a tick; the reader calibrates ticks against the
//! system clock (`ffb-fast-bridge` `speed.rs`).

/// What is counted.
pub const STEPS: usize = 0;
/// `set_param` calls made by the publish walk (the publishing step included).
pub const SET_PARAM: usize = 1;
/// Publish deliveries the key-interest mask skipped (no `set_param` call).
pub const SKIPPED: usize = 2;
/// `steps::init_param` calls (a build-time parameter of a sequence step).
pub const INIT_PARAM: usize = 3;
/// Entries pushed onto the stack by sequences.
pub const ENTRIES: usize = 4;
/// `moves::update_move_squares` calls.
pub const MOVE_SQUARES: usize = 5;
/// Published parameters (walks).
pub const PUBLISHES: usize = 6;
/// Ticks inside `Steps::start` / `Steps::command` (with the clock's own cost: see [`now`]).
pub const NS_STEP: usize = 7;
/// Ticks pushing sequences onto the stack.
pub const NS_PUSH: usize = 8;
/// Ticks in publish walks.
pub const NS_PUBLISH: usize = 9;
/// Ticks of an empty interval, once a step: the clock's own cost, to subtract.
pub const NS_CLOCK: usize = 10;
/// Ticks inside `moves::update_move_squares` (part of its step's ticks).
pub const NS_MOVE_SQUARES: usize = 11;
/// Ticks inside `select::check_for_staller` (part of its step's ticks).
pub const NS_STALLING: usize = 12;
/// Ticks inside `seq::emit`: the template copied into the effects and patched (part of its
/// step's ticks).
pub const NS_EMIT: usize = 13;
/// Ticks inside `Machine::finish` (the pushes and publish walks included).
pub const NS_FINISH: usize = 14;
/// Ticks inside `Machine::apply`, everything included.
pub const NS_APPLY: usize = 15;
/// `Machine::apply` calls.
pub const APPLIES: usize = 16;
/// `seq::emit` calls.
pub const EMITS: usize = 17;
/// `select::check_for_staller` calls.
pub const STALLING: usize = 18;
/// Steps that took the machine's short way (next, nothing asked of the stack).
pub const PLAIN_STEPS: usize = 19;
/// Steps the machine dropped without a dispatch (`Steps::inert`).
pub const INERT_STEPS: usize = 20;
pub const N: usize = 21;

pub const NAMES: [&str; N] = [
    "steps", "set_param", "skipped", "init_param", "entries", "move_squares", "publishes", "ns_step", "ns_push", "ns_publish",
    "ns_clock", "ns_move_sq", "ns_stalling", "ns_emit", "ns_finish", "ns_apply", "applies", "emits", "stalling", "plain_steps",
    "inert_steps",
];

/// Whether counter `which` holds clock ticks (to be converted) and not a count.
pub const fn is_time(which: usize) -> bool {
    matches!(which, NS_STEP | NS_PUSH | NS_PUBLISH | NS_CLOCK | NS_MOVE_SQUARES | NS_STALLING | NS_EMIT | NS_FINISH | NS_APPLY)
}

/// Step kinds the per-kind clock holds.
pub const KINDS: usize = 256;

/// Whether the crate was built with the counters.
pub const ENABLED: bool = cfg!(feature = "counters");

#[cfg(feature = "counters")]
mod on {
    use core::sync::atomic::{AtomicU64, Ordering};

    #[allow(clippy::declare_interior_mutable_const)]
    const ZERO: AtomicU64 = AtomicU64::new(0);
    pub static COUNT: [AtomicU64; super::N] = [ZERO; super::N];

    /// A plain add (see the file comment).
    #[inline(always)]
    pub fn bump(c: &AtomicU64, n: u64) {
        c.store(c.load(Ordering::Relaxed).wrapping_add(n), Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn add(which: usize, n: u64) {
        bump(&COUNT[which], n);
    }

    pub static KIND_NS: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KIND_N: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_N: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_CALLED: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_WALKED: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];

    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    pub fn now() -> u64 {
        // The time stamp counter: no memory is touched, no state is changed.
        unsafe { core::arch::x86_64::_rdtsc() }
    }

    #[cfg(not(target_arch = "x86_64"))]
    #[inline]
    pub fn now() -> u64 {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
    }

    pub fn take() -> [u64; super::N] {
        let mut out = [0; super::N];
        let mut i = 0;
        while i < super::N {
            out[i] = COUNT[i].swap(0, Ordering::Relaxed);
            i += 1;
        }
        out
    }

    pub fn reset_kinds() {
        let mut i = 0;
        while i < super::KINDS {
            KIND_NS[i].store(0, Ordering::Relaxed);
            KIND_N[i].store(0, Ordering::Relaxed);
            KEY_N[i].store(0, Ordering::Relaxed);
            KEY_CALLED[i].store(0, Ordering::Relaxed);
            KEY_WALKED[i].store(0, Ordering::Relaxed);
            i += 1;
        }
    }
}

/// Add `n` to a counter.
#[cfg(feature = "counters")]
#[inline(always)]
pub fn add(which: usize, n: u64) {
    on::add(which, n);
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn add(_which: usize, _n: u64) {}

/// A clock reading in ticks (0 without the feature); see the file comment. Only sums over many
/// intervals mean anything, and `NS_CLOCK` holds what an empty interval reads.
#[cfg(feature = "counters")]
#[inline(always)]
pub fn now() -> u64 {
    on::now()
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn now() -> u64 {
    0
}

/// Add the time since `t0` (a [`now`] reading) to a counter.
#[inline(always)]
pub fn lap(which: usize, t0: u64) {
    if ENABLED {
        add(which, now().wrapping_sub(t0));
    }
}

/// Add the time since `t0` to `NS_STEP` and to the clock of a step kind, and an empty
/// interval to `NS_CLOCK`.
#[cfg(feature = "counters")]
#[inline(always)]
pub fn lap_kind(kind: usize, t0: u64) {
    let t1 = now();
    add(NS_STEP, t1.wrapping_sub(t0));
    on::bump(&on::KIND_NS[kind % KINDS], t1.wrapping_sub(t0));
    on::bump(&on::KIND_N[kind % KINDS], 1);
    let t2 = now();
    add(NS_CLOCK, now().wrapping_sub(t2));
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn lap_kind(_kind: usize, _t0: u64) {}

/// One publish of parameter key `key`: `called` `set_param` calls over `walked` entries.
#[cfg(feature = "counters")]
#[inline]
pub fn publish_of(key: usize, called: u64, walked: u64) {
    on::bump(&on::KEY_N[key % KINDS], 1);
    on::bump(&on::KEY_CALLED[key % KINDS], called);
    on::bump(&on::KEY_WALKED[key % KINDS], walked);
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn publish_of(_key: usize, _called: u64, _walked: u64) {}

/// The publishes of parameter key `key` since the start: (publishes, `set_param` calls,
/// entries walked). All 0 without the feature.
#[cfg(feature = "counters")]
pub fn key_count(key: usize) -> (u64, u64, u64) {
    use core::sync::atomic::Ordering;
    (
        on::KEY_N[key % KINDS].load(Ordering::Relaxed),
        on::KEY_CALLED[key % KINDS].load(Ordering::Relaxed),
        on::KEY_WALKED[key % KINDS].load(Ordering::Relaxed),
    )
}

#[cfg(not(feature = "counters"))]
pub fn key_count(_key: usize) -> (u64, u64, u64) {
    (0, 0, 0)
}

/// The clock of step kind `kind` since the start (or the last [`reset_kinds`]): (ticks, runs).
/// (0, 0) without the feature.
#[cfg(feature = "counters")]
pub fn kind_clock(kind: usize) -> (u64, u64) {
    use core::sync::atomic::Ordering;
    (on::KIND_NS[kind % KINDS].load(Ordering::Relaxed), on::KIND_N[kind % KINDS].load(Ordering::Relaxed))
}

#[cfg(not(feature = "counters"))]
pub fn kind_clock(_kind: usize) -> (u64, u64) {
    (0, 0)
}

/// Read every counter and set it back to 0. All 0 without the feature.
#[cfg(feature = "counters")]
pub fn take() -> [u64; N] {
    on::take()
}

#[cfg(not(feature = "counters"))]
pub fn take() -> [u64; N] {
    [0; N]
}

/// Set the per-kind and per-key clocks back to 0.
#[cfg(feature = "counters")]
pub fn reset_kinds() {
    on::reset_kinds();
}

#[cfg(not(feature = "counters"))]
pub fn reset_kinds() {}
