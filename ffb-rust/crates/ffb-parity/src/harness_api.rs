//! Read-only doorway for the fast-core bridge (`ffb-fast-bridge`, FAST_CORE_SPEC §F ground
//! rule 3): the two things it needs to build the same games as `--bench` (`run_bench_game`), so
//! team construction is not copied. Nothing here starts a process; the parity-mode functions of
//! `runner` stay private to this crate.

use ffb_model::model::team::Team;

/// The option list `run_bench_game` passes to `GameState::new_full_pregame`.
pub use crate::runner::BASELINE_SETUP_OPTIONS;

/// The team `run_bench_game` builds for a roster name, side (`"home"` / `"away"`) and edition.
pub fn make_team(roster_name: &str, side: &str, edition: &str) -> Team {
    crate::runner::make_team(roster_name, side, edition)
}
