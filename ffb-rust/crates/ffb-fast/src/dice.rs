//! Dice (FAST_CORE_SPEC §6, backlog F3.6). Every random draw of the fast core goes through
//! [`Dice`].
//!
//! Re-expresses `ffb-model/src/util/rng.rs` (`GameRng`: xoshiro256** seeded through SplitMix64,
//! die rolls by rejection sampling, a call counter that counts every raw draw) and
//! `ffb-model/src/util/java_random.rs` (`JavaRandom`, the `java.util.Collections` stream held in
//! `Game.collections_rng`).

/// What a draw is for. Search uses it to decide how to treat a chance node; the seeded dice
/// ignore it. Extended as steps are ported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum RollKind {
    Other = 0,
    Dodge,
    Rush,
    PickUp,
    Block,
    Armour,
    Injury,
    Casualty,
    Scatter,
    ThrowIn,
    Catch,
    Pass,
    Interception,
    Foul,
    Kickoff,
    Weather,
    Coin,
}

/// The source of every random value in the fast core.
pub trait Dice {
    /// A die of `sides` sides on the main stream, 1..=sides. `GameRng::die`.
    fn die(&mut self, sides: u32, kind: RollKind) -> i32;
    /// `java.util.Random.nextInt(bound)` on the collections stream, 0..bound.
    /// `JavaRandom::next_int`.
    fn collections_next_int(&mut self, bound: i32) -> i32;
    /// Raw draws made on the main stream so far (`GameRng::call_count`).
    fn main_calls(&self) -> u64;
    /// A copy of the dice to go back to (`*self = copy`), for dice that are plain data; `None`
    /// for dice that cannot be taken back. A fast path that rolls (`fastpath.rs`) rolls only
    /// with a copy in hand, and its checks put the copy back to run the machine on the same
    /// dice.
    #[inline]
    fn snapshot(&self) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }

    /// (F17.1) Whether these dice record reports (`report.rs`). A report site is written
    /// `if D::RECORDS { dice.report(..) }`: with `false` (every dice but the bridge's recorder)
    /// the branch is a constant and the record is never built. While it holds, the rule set
    /// plays without its fast paths (`rules::Bb25::shortcut` / `tail`), on the step machine,
    /// where the report sites are.
    const RECORDS: bool = false;

    /// (F17.1) One report, in the engine's order. Nothing unless [`Dice::RECORDS`].
    #[inline(always)]
    fn report(&mut self, _r: crate::report::Rep) {}

    /// `GameRng::d6`.
    #[inline]
    fn d6(&mut self, kind: RollKind) -> i32 {
        self.die(6, kind)
    }
    /// `GameRng::d8`.
    #[inline]
    fn d8(&mut self, kind: RollKind) -> i32 {
        self.die(8, kind)
    }
    /// `GameRng::d3`.
    #[inline]
    fn d3(&mut self, kind: RollKind) -> i32 {
        self.die(3, kind)
    }
    /// `GameRng::roll_block_die`: one block die, a d6. The existing engine reads a test-roll
    /// queue first; the fast core has none.
    #[inline]
    fn block_die(&mut self) -> i32 {
        self.die(6, RollKind::Block)
    }
    /// `GameRng::roll_scatter_direction`: a d8.
    #[inline]
    fn scatter_direction(&mut self) -> i32 {
        self.die(8, RollKind::Scatter)
    }
    /// `GameRng::range`: 0..n, drawn as `die(n) - 1`; 0 without a draw when `n` is 0.
    #[inline]
    fn range(&mut self, n: u32, kind: RollKind) -> u32 {
        if n == 0 {
            0
        } else {
            (self.die(n, kind) - 1) as u32
        }
    }
}

/// The two streams exactly as the existing engine draws them. Plain data: copying it forks the
/// dice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeededDice {
    /// xoshiro256** state.
    s: [u64; 4],
    /// `GameRng::call_count`: raw draws, rejected ones included.
    pub calls: u64,
    /// `JavaRandom::seed` (48 bits, already scrambled).
    java_seed: u64,
    /// Raw steps of the collections stream since seeding. The existing engine keeps no such
    /// counter; the bridge compares the stream state instead.
    pub java_calls: u64,
}

const JAVA_MULTIPLIER: u64 = 0x5DEE_CE66D;
const JAVA_ADDEND: u64 = 0xB;
const JAVA_MASK: u64 = (1 << 48) - 1;

/// `DriverGameState::from_game`: the collections stream of a game is seeded with
/// `(seed as i64) ^ 0x5EED_C011_3C71_04` (kept equal to the parity harness).
pub const COLLECTIONS_SEED_XOR: i64 = 0x5EED_C011_3C71_04;

impl SeededDice {
    /// The dice of a game started from `seed`: `GameRng::new(seed)` and the collections stream
    /// as `DriverGameState::from_game` seeds it.
    pub fn new(seed: u64) -> Self {
        Self::with_collections_seed(seed, (seed as i64) ^ COLLECTIONS_SEED_XOR)
    }

    /// `GameRng::new(seed)` with `JavaRandom::new(collections_seed)`.
    pub fn with_collections_seed(seed: u64, collections_seed: i64) -> Self {
        // rand_xoshiro `Xoshiro256StarStar::seed_from_u64`: four SplitMix64 outputs.
        let mut x = seed;
        let mut s = [0u64; 4];
        for word in s.iter_mut() {
            x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            *word = z ^ (z >> 31);
        }
        SeededDice {
            s,
            calls: 0,
            java_seed: ((collections_seed as u64) ^ JAVA_MULTIPLIER) & JAVA_MASK,
            java_calls: 0,
        }
    }

    /// The dice of a game from `seed` after `main_calls` raw draws on the main stream, with the
    /// collections stream in state `java_seed`. The bridge enters a running game with this: the
    /// existing `GameRng` does not expose its generator, but its counter counts every raw draw.
    pub fn resume(seed: u64, main_calls: u64, java_seed: u64) -> Self {
        let mut d = Self::new(seed);
        for _ in 0..main_calls {
            d.next_u64();
        }
        d.calls = main_calls;
        d.java_seed = java_seed & JAVA_MASK;
        d
    }

    /// The collections stream's state (`JavaRandom::seed`).
    pub fn java_seed(&self) -> u64 {
        self.java_seed
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// `JavaRandom::next`: a signed value of `bits` bits.
    #[inline]
    fn java_next(&mut self, bits: u32) -> i32 {
        self.java_seed = self.java_seed.wrapping_mul(JAVA_MULTIPLIER).wrapping_add(JAVA_ADDEND) & JAVA_MASK;
        self.java_calls += 1;
        (self.java_seed >> (48 - bits)) as u32 as i32
    }
}

impl Dice for SeededDice {
    /// `GameRng::die`: accept a raw value below `u64::MAX - (u64::MAX % sides)`, count every
    /// raw draw.
    #[inline]
    fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
        let s = sides as u64;
        let threshold = u64::MAX - (u64::MAX % s);
        loop {
            let v = self.next_u64();
            self.calls += 1;
            if v < threshold {
                return (v % s + 1) as i32;
            }
        }
    }

    /// `JavaRandom::next_int`, with Java's power-of-two shortcut and rejection loop.
    fn collections_next_int(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0);
        if (bound & -bound) == bound {
            let n = self.java_next(31) as i64;
            return ((bound as i64).wrapping_mul(n) >> 31) as i32;
        }
        loop {
            let bits = self.java_next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }

    #[inline]
    fn main_calls(&self) -> u64 {
        self.calls
    }

    #[inline]
    fn snapshot(&self) -> Option<Self> {
        Some(*self)
    }
}

/// `java_random::collections_shuffle` on a slice, drawing from the collections stream:
/// `for (int i = size; i > 1; i--) swap(list, i - 1, rnd.nextInt(i));`
pub fn collections_shuffle<T, D: Dice>(list: &mut [T], dice: &mut D) {
    let mut i = list.len();
    while i > 1 {
        let j = dice.collections_next_int(i as i32) as usize;
        list.swap(i - 1, j);
        i -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Derived from `java_random.rs` `next_int_matches_the_jvm` (values captured from a JVM).
    #[test]
    fn collections_next_int_matches_the_jvm() {
        let vectors: &[(i64, [i32; 12])] = &[
            (0, [5, 6, 1, 4, 5, 2, 2, 1, 6, 2, 1, 2]),
            (1, [5, 0, 3, 3, 1, 0, 0, 1, 3, 6, 5, 5]),
            (12345, [2, 4, 7, 7, 6, 0, 2, 4, 6, 1, 1, 1]),
            (987654321, [2, 7, 6, 1, 0, 1, 0, 2, 2, 4, 6, 0]),
            (-42, [2, 3, 0, 5, 2, 6, 4, 3, 4, 3, 4, 3]),
        ];
        for (seed, expected) in vectors {
            let mut d = SeededDice::with_collections_seed(0, *seed);
            let mut got = [0i32; 12];
            for slot in got.iter_mut().take(6) {
                *slot = d.collections_next_int(8);
            }
            for slot in got.iter_mut().skip(6) {
                *slot = d.collections_next_int(7);
            }
            assert_eq!(&got, expected, "seed {seed}");
        }
    }

    /// Derived from `java_random.rs` `collections_shuffle_matches_the_jvm`.
    #[test]
    fn collections_shuffle_matches_the_jvm() {
        let vectors: &[(i64, &[i32])] = &[
            (0, &[1, 8, 4, 5, 7, 2, 3, 6]),
            (1, &[6, 7, 2, 3, 10, 12, 8, 1, 11, 4, 9, 13, 5]),
            (12345, &[1, 3, 2]),
            (987654321, &[5, 7, 13, 12, 4, 3, 9, 10, 1, 2, 6, 8, 11]),
            (-42, &[2, 1]),
        ];
        for (seed, expected) in vectors {
            let mut list = [0i32; 13];
            let n = expected.len();
            for (i, v) in list.iter_mut().enumerate().take(n) {
                *v = i as i32 + 1;
            }
            let mut d = SeededDice::with_collections_seed(0, *seed);
            collections_shuffle(&mut list[..n], &mut d);
            assert_eq!(&list[..n], *expected, "seed {seed} n {n}");
        }
    }

    /// Derived from `java_random.rs` `shuffle_of_one_or_zero_elements_draws_nothing`.
    #[test]
    fn shuffle_of_one_or_zero_elements_draws_nothing() {
        for n in [0usize, 1] {
            let mut list = [7i32; 1];
            let mut d = SeededDice::with_collections_seed(0, 12345);
            collections_shuffle(&mut list[..n], &mut d);
            assert_eq!(d.java_calls, 0);
        }
    }

    /// Derived from `rng.rs` `d6_in_range`, `range_in_bounds`, `deterministic`.
    #[test]
    fn dice_stay_in_range_and_repeat_per_seed() {
        let mut a = SeededDice::new(42);
        let mut b = SeededDice::new(42);
        for _ in 0..1000 {
            let r = a.d6(RollKind::Other);
            assert!((1..=6).contains(&r));
            assert_eq!(r, b.d6(RollKind::Other));
            assert!(a.range(8, RollKind::Other) < 8);
            b.range(8, RollKind::Other);
        }
        assert_eq!(a, b);
    }

    #[test]
    fn resume_reaches_the_same_stream_position() {
        let mut a = SeededDice::new(9);
        for i in 0..500 {
            a.die(3 + (i % 9), RollKind::Other);
        }
        a.collections_next_int(7);
        let mut b = SeededDice::resume(9, a.calls, a.java_seed());
        for _ in 0..50 {
            assert_eq!(a.d6(RollKind::Other), b.d6(RollKind::Other));
            assert_eq!(a.collections_next_int(11), b.collections_next_int(11));
        }
    }
}
