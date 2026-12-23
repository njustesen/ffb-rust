//! F3.6: the fast core's seeded dice against the existing engine's `GameRng` and `JavaRandom`.

use ffb_fast::dice::{Dice, RollKind, SeededDice, COLLECTIONS_SEED_XOR};
use ffb_model::util::java_random::JavaRandom;
use ffb_model::util::rng::GameRng;

/// Draws per seed: the backlog's 10^6 in an optimised build, fewer in a debug build.
const DRAWS: usize = if cfg!(debug_assertions) { 20_000 } else { 1_000_000 };

/// Every die size the engine rolls, in a fixed mixed order, so rejections occur (3, 6, 12, 26).
const SIDES: [u32; 10] = [6, 6, 8, 3, 6, 2, 16, 12, 26, 4];

#[test]
fn the_main_stream_equals_game_rng_on_100_seeds() {
    for seed in 0u64..100 {
        let seed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed;
        let mut old = GameRng::new(seed);
        let mut new = SeededDice::new(seed);
        for i in 0..DRAWS {
            let sides = SIDES[i % SIDES.len()];
            assert_eq!(old.die(sides), new.die(sides, RollKind::Other), "seed {seed} draw {i}");
        }
        assert_eq!(old.call_count, new.main_calls(), "seed {seed}: call counter");
    }
}

#[test]
fn the_collections_stream_equals_java_random_on_100_seeds() {
    for seed in 0u64..100 {
        let mut old = JavaRandom::new((seed as i64) ^ COLLECTIONS_SEED_XOR);
        let mut new = SeededDice::new(seed);
        for i in 0..DRAWS / 10 {
            let bound = 1 + (i % 17) as i32;
            assert_eq!(old.next_int(bound), new.collections_next_int(bound), "seed {seed} draw {i}");
        }
        // `JavaRandom` prints its state; the fast dice hold the same number.
        assert_eq!(format!("{old:?}"), format!("JavaRandom {{ seed: {} }}", new.java_seed()));
    }
}

#[test]
fn resume_continues_a_game_rng_stream() {
    let seed = 20_251_222;
    let mut old = GameRng::new(seed);
    for i in 0..5_000 {
        old.die(SIDES[i % SIDES.len()]);
    }
    let mut new = SeededDice::resume(seed, old.call_count, 0);
    for i in 0..5_000 {
        let sides = SIDES[i % SIDES.len()];
        assert_eq!(old.die(sides), new.die(sides, RollKind::Other));
    }
    assert_eq!(old.call_count, new.main_calls());
}
