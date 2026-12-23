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
pub const N: usize = 7;

pub const NAMES: [&str; N] = ["steps", "set_param", "skipped", "init_param", "entries", "move_squares", "publishes"];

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

/// Read every counter and set it back to 0. All 0 without the feature.
#[cfg(feature = "counters")]
pub fn take() -> [u64; N] {
    on::take()
}

#[cfg(not(feature = "counters"))]
pub fn take() -> [u64; N] {
    [0; N]
}
