//! The harness modules as a library, for the crates that reuse them (ffb-server seats
//! `model_agent::ModelAgent` as a built-in coach). The `ffb-parity` binary (`main.rs`) declares the
//! same modules itself and does not go through this file.
#![allow(dead_code, unused_imports)]

mod runner;
mod stars;
mod log_format;
mod comparator;
mod legal_set;
// UPSTREAM_BACKLOG U5.1: the BC set's tape verdict (ffb-server `tape::compare_streams`) compares
// the two replays' report and event streams with these.
pub mod report_compare;
#[allow(dead_code)]
pub mod event_compare;
mod update_progress;
mod network_test;
mod state_hash;
mod coverage_report;
mod t3_checklist;
mod visual;
mod setup_record;
mod decision_record;
#[allow(dead_code, unused_mut)]
#[path = "replay/mde.rs"]
mod mde;
pub mod model_agent;
mod behaviour;
mod replay_record;
mod debug_rng;
// FAST_CORE_SPEC §F: team construction for the fast-core bridge. Not declared in `main.rs`, so
// the `ffb-parity` binary is built from the same sources as before.
pub mod harness_api;
