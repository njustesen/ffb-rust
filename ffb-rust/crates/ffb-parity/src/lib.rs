//! The harness modules as a library, for the crates that reuse them (ffb-server seats
//! `model_agent::ModelAgent` as a built-in coach). The `ffb-parity` binary (`main.rs`) declares the
//! same modules itself and does not go through this file.
#![allow(dead_code, unused_imports)]

mod runner;
mod stars;
mod log_format;
mod comparator;
mod legal_set;
mod report_compare;
#[allow(dead_code)]
mod event_compare;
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
