//! Bridge between the existing engine (`ffb-engine`) and the fast core (`ffb-fast`).
//! Specification: `docs/FAST_CORE_SPEC.md` §3.1, §11. Backlog groups F3 and F5.
//!
//! Everything that needs both engines lives here: conversion of a running game to a fast state,
//! the canonical form both engines are compared on, and the differential runner. This crate
//! never starts a process (ground rule 2: no JVM, ever); `ffb-fast/tests/source_checks.rs` holds
//! that.

pub mod cache;
pub mod cache_run;
pub mod census;
mod codec;
pub mod convert;
pub mod decider_ref;
pub mod enum_maps;
pub mod forced;
pub mod harness;
pub mod host;
pub mod jobs;
pub mod ledger;
pub mod legal_bridge;
pub mod legal_dialog;
pub mod legal_probe;
pub mod legal_selfplay;
mod legal_routes_ref;
pub mod props_gen;
pub mod reports;
pub mod runner;
pub mod search_api;
pub mod speed;
pub mod stack_convert;
pub mod start_gen;
pub mod start_run;
pub mod view;

#[cfg(test)]
mod acting_tests;
#[cfg(test)]
mod enum_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod moves_tests;
#[cfg(test)]
mod select_tests;
#[cfg(test)]
mod stalling_tests;

#[cfg(test)]
mod dice_tests;
#[cfg(test)]
mod model_tests;
