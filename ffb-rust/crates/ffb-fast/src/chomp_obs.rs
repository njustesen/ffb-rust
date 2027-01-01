//! (F17.1) The hook of the bb2025 `ChompRemovalObserver`'s reports. `Board::set_state` /
//! `set_coord` have no dice: the recorder (`ffb-fast-bridge` `reports.rs`) sets a sink for the
//! apply it records (thread-local) and makes the record (`report::chomp_rec::record`); without a
//! sink (every other use of the fast core) a removal costs the test of the empty sink in the
//! removal's own cold path, and the paths without a removal are unchanged. The hook names no
//! report type.
//!
//! (F17.1 close-out) A module of its own, out of `board.rs`: the cache's conversion key
//! (`ffb-fast-bridge` `build.rs` `HOOKS`) does not follow it, because [`observed`] takes the
//! board by shared reference and returns nothing, so it cannot change a converted position; an
//! edit here (or in the reports behind it) keeps every recording's conversion. `cache.rs`
//! `the_conversion_key_skips_comments_tests_and_the_report_hooks` holds that signature.

use crate::board::{Board, Slot};
use std::cell::Cell;

/// A sink: the board after the removal, the chomper and the chompees it let go.
pub type Sink = fn(&Board, Slot, &[Slot]);

thread_local! {
    static SINK: Cell<Option<Sink>> = const { Cell::new(None) };
}

/// The sink of this thread's removals (`None`: no records).
pub fn set_sink(sink: Option<Sink>) {
    SINK.with(|s| s.set(sink));
}

/// A removal of `chomper` that let `freed` go: to the sink, when one is set.
#[cold]
#[inline(never)]
pub fn observed(board: &Board, chomper: Slot, freed: &[Slot]) {
    if let Some(sink) = SINK.with(|s| s.get()) {
        sink(board, chomper, freed);
    }
}
