//! Fast BB2025 simulation core. Specification and backlog: `docs/FAST_CORE_SPEC.md` (§F).
//!
//! This crate re-expresses the BB2025 rules of the existing engine (`ffb-engine`, itself a 1:1
//! port of the Java server) on flat data. It is NOT a 1:1 port in structure. Its rule is: every
//! function names the engine file it re-expresses, and is closed only by a differential match
//! against that code (`ffb-fast-bridge`).
//!
//! Hot-path rules, held by `tests/source_checks.rs`: no heap types, no I/O, no environment
//! reads, no process spawning, no random generator outside `dice`.

pub mod acting;
pub mod block_class;
pub mod board;
pub mod chomp_obs;
pub mod consumers;
pub mod counters;
pub mod dice;
pub mod entry;
pub mod enums;
pub mod fastpath;
pub mod fo_squares;
pub mod game;
pub mod geom;
pub mod init_selecting;
pub mod injury;
pub mod interest;
pub mod legal;
pub mod limits;
pub mod machine;
pub mod moves;
pub mod passing;
pub mod players;
pub mod props;
pub mod pstate;
pub mod report;
pub mod reroll;
pub mod rules;
pub mod select;
pub mod seq;
pub mod seqs;
pub mod stack;
pub mod steps;
pub mod state;
pub mod state_hash;
