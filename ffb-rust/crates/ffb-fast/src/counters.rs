//! Work counters for tuning (feature `counters`, off by default). With the feature off every
//! function here is empty and inlined away: the hot path carries nothing.
//!
//! The counters are process-wide (one benchmark thread reads them); they are never state of a
//! game and no rule reads them.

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
/// Nanoseconds inside `Steps::start` / `Steps::command` (with the clock's own cost: see
/// [`now`]).
pub const NS_STEP: usize = 7;
/// Nanoseconds pushing sequences onto the stack.
pub const NS_PUSH: usize = 8;
/// Nanoseconds in publish walks.
pub const NS_PUBLISH: usize = 9;
/// Nanoseconds of an empty interval, once a step: the clock's own cost, to subtract.
pub const NS_CLOCK: usize = 10;
pub const N: usize = 11;

pub const NAMES: [&str; N] = [
    "steps", "set_param", "skipped", "init_param", "entries", "move_squares", "publishes", "ns_step", "ns_push", "ns_publish",
    "ns_clock",
];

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

    #[inline]
    pub fn add(which: usize, n: u64) {
        COUNT[which].fetch_add(n, Ordering::Relaxed);
    }

    pub static KIND_NS: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KIND_N: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_N: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_CALLED: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    pub static KEY_WALKED: [AtomicU64; super::KINDS] = [ZERO; super::KINDS];
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

    #[inline]
    pub fn now() -> u64 {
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
}

/// Add `n` to a counter.
#[cfg(feature = "counters")]
#[inline]
pub fn add(which: usize, n: u64) {
    on::add(which, n);
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn add(_which: usize, _n: u64) {}

/// A clock reading in nanoseconds (0 without the feature). The clock is coarse (100 ns on
/// Windows) and costs about as much as a small step: only sums over many intervals mean
/// anything, and `NS_CLOCK` holds what an empty interval reads.
#[cfg(feature = "counters")]
#[inline]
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
#[inline]
pub fn lap_kind(kind: usize, t0: u64) {
    use core::sync::atomic::Ordering;
    let t1 = now();
    add(NS_STEP, t1.wrapping_sub(t0));
    on::KIND_NS[kind % KINDS].fetch_add(t1.wrapping_sub(t0), Ordering::Relaxed);
    on::KIND_N[kind % KINDS].fetch_add(1, Ordering::Relaxed);
    add(NS_CLOCK, now().wrapping_sub(t1));
}

#[cfg(not(feature = "counters"))]
#[inline(always)]
pub fn lap_kind(_kind: usize, _t0: u64) {}

/// One publish of parameter key `key`: `called` `set_param` calls over `walked` entries.
#[cfg(feature = "counters")]
#[inline]
pub fn publish_of(key: usize, called: u64, walked: u64) {
    use core::sync::atomic::Ordering;
    on::KEY_N[key % KINDS].fetch_add(1, Ordering::Relaxed);
    on::KEY_CALLED[key % KINDS].fetch_add(called, Ordering::Relaxed);
    on::KEY_WALKED[key % KINDS].fetch_add(walked, Ordering::Relaxed);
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

/// The clock of step kind `kind` since the start: (nanoseconds, runs). (0, 0) without the
/// feature.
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
