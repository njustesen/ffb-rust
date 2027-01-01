//! F17.2: the host side of the fast engine's model view (`docs/fast/F17_2_MODEL_VIEW.md`).
//!
//! The design names a crate `ffb-fast-host` for this. A new workspace member changes the
//! workspace manifest and `Cargo.lock`, which are in the differential cache's slow key
//! (`build.rs` `ENGINE_OTHER`, the manifest text), so it would force every recording to be made
//! again. Until the planned key move (the key narrowing of section 6.1) the host code lives here,
//! in modules outside `SLOW_FILES` and outside the conversion closure: nothing in this directory
//! is named by `convert.rs`, `codec.rs`, `enum_maps.rs` or the slow bridge files, so neither key
//! moves. It can be split out into its own crate in one key move later.
//!
//! - [`match_static`] (W1): the static table of a match, `MatchStatic`.
//! - [`model_probe`] (W0): the measurement mode `fast-bench --model-probe`.
//! - [`carry`] (W2): the host carry (class B), filled from the fast core's `Rep::Res` records.

pub mod carry;
pub mod match_static;
pub mod model_probe;
