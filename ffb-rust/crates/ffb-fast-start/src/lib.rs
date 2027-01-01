//! The standalone start of a fast-core game (F12.27, `docs/fast/STANDALONE_START.md`): two
//! team specs, the options and a seed become the fast core's game at its first decision, with
//! no existing engine involved.
//!
//! Construction code only (the hot-path rules of `ffb-fast` do not apply here: it allocates).
//! Its only dependency is `ffb-fast`; the tables of the existing engine it needs are generated
//! into `data25.rs` by `ffb-fast-bridge` (`fast-bench --gen-data25`), and the bridge's tests
//! hold every value built here equal to what the bridge builds from the engine.
//!
//! The search's entry is [`start_game`]: the public `ffb_fast::game::Game` at the first
//! decision, to fork, apply and hash (`docs/fast/SEARCH_API.md`).
//!
//! ```ignore
//! use ffb_fast_start::{data25, start_game, TeamSpec};
//! let home = TeamSpec::lineman("home", "lineman");
//! let away = TeamSpec::lineman("away", "lineman");
//! let (g, slots) = start_game(&home, &away, data25::BASELINE_OPTIONS, 7).unwrap();
//! // g waits at the coin toss: g.clone(), g.apply_seeded(action, seed, &mut fx), g.hash().
//! ```

pub mod data25;
pub mod game_start;
pub mod options;
pub mod tables;
pub mod team;

pub use game_start::{build, start, start_game, start_game_bought, start_in, start_in_with, Built, Slots, Started};
pub use options::Options;
pub use team::{PlayerSpec, Pos, TeamSpec};
