//! com.fumbbl.ffb.server.DiceRoller. Its whole job (test-roll queues per `DiceCategory`,
//! then the server's Fortuna or a seeded delegate) is done by the game's `GameRng`, which every
//! step already receives: `rollDice(int)` is `GameRng::die`, `rollDice(DiceCategory)`
//! `roll_category`, `rollBlockDice` `roll_block_die` per die, `rollScatterDirection`
//! `roll_scatter_direction`, `addTestRoll(command, game, team)` `add_test_roll_command`,
//! `getTestRolls` / `clearTestRolls` the same names. Re-exported under Java's name for the
//! 1:1 file mapping.
pub use ffb_model::util::rng::GameRng as DiceRoller;
