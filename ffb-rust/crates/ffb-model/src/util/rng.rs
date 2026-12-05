use rand::RngCore;
use rand::SeedableRng;
use rand_xoshiro::Xoshiro256StarStar;

// ── EntropySource (translated from com.fumbbl.ffb.util.rng.EntropySource) ──

/// 1:1 translation of `com.fumbbl.ffb.util.rng.EntropySource`.
pub trait EntropySource {
    fn has_enough_entropy(&self) -> bool;
    fn get_entropy(&mut self) -> u8;
}

/// Minimal counter-based implementation for testing.
#[derive(Debug, Default)]
pub struct CounterEntropySource { counter: u8 }
impl CounterEntropySource { pub fn new() -> Self { Self::default() } }
impl EntropySource for CounterEntropySource {
    fn has_enough_entropy(&self) -> bool { true }
    fn get_entropy(&mut self) -> u8 { let v = self.counter; self.counter = self.counter.wrapping_add(1); v }
}

/// Per-roll stderr tracing, enabled by the FFB_DICE_TRACE env var.
fn dice_trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("FFB_DICE_TRACE").is_some())
}

/// Die positions to print a backtrace for, from the comma-separated FFB_DIE_AT env var.
///
/// The single most effective parity tool there is: when the two engines' dice streams diverge at
/// call N, `FFB_DIE_AT=N` names the exact Rust function that drew it — which repeatedly turns out
/// to be a file other than the one that looked responsible (stale duplicate impls, or a shared
/// step standing in for a per-edition one). Parsed once; empty and free when the var is unset.
fn die_at_positions() -> &'static [u64] {
    static POSITIONS: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    POSITIONS.get_or_init(|| {
        std::env::var("FFB_DIE_AT")
            .map(|v| v.split(',').filter_map(|s| s.trim().parse::<u64>().ok()).collect())
            .unwrap_or_default()
    })
}

/// Seeded deterministic RNG matching Java's Xoshiro256StarStar exactly.
/// Seeding uses SplitMix64 (same constants as Java's Xoshiro256StarStar.java).
/// Die rolls use rejection sampling: threshold = u64::MAX - (u64::MAX % sides);
/// accept only if raw u64 < threshold; result = raw % sides + 1.
/// This matches Java's getDieRoll(int s) exactly.
///
/// It also stands in for the server's `DiceRoller` (DiceRoller.java): the test rolls a coach
/// queues with `/roll` come first, per dice category, and a `DieSource` (the server's Fortuna)
/// can replace the seeded stream, as `Fortuna.setDelegate` replaces Fortuna in the other
/// direction for parity runs.
pub struct GameRng {
    inner: Xoshiro256StarStar,
    pub call_count: u64,
    /// The die source when it is not the seeded Xoshiro stream (the server's Fortuna).
    source: Option<Box<dyn DieSource>>,
    /// Java `DiceRoller.testRolls`: category name -> queued test rolls, in order.
    test_rolls: Vec<(String, Vec<i32>)>,
}

/// A die source other than the seeded stream: Java `DiceRoller` reading
/// `getServer().getFortuna().getDieRoll(sides)`.
pub trait DieSource: Send {
    fn get_die_roll(&mut self, sides: i32) -> i32;
}

/// Java `DiceCategory.name` of the plain category (`new DiceCategory()`).
pub const GENERAL_DICE_CATEGORY: &str = "General";

impl GameRng {
    pub fn new(seed: u64) -> Self {
        GameRng { inner: Xoshiro256StarStar::seed_from_u64(seed), call_count: 0, source: None, test_rolls: Vec::new() }
    }

    /// Dice from `source` from now on (the server's Fortuna).
    pub fn set_source(&mut self, source: Box<dyn DieSource>) {
        self.source = Some(source);
    }

    /// Java `DiceRoller.addTestRoll(roll)` / `addTestRoll(category)`: queue a test roll.
    pub fn add_test_roll(&mut self, category: &str, roll: i32) {
        match self.test_rolls.iter_mut().find(|(name, _)| name == category) {
            Some((_, list)) => list.push(roll),
            None => self.test_rolls.push((category.to_string(), vec![roll])),
        }
    }

    /// Java `DiceRoller.getTestRolls()`.
    pub fn test_rolls(&self) -> &[(String, Vec<i32>)] {
        &self.test_rolls
    }

    /// Java `DiceRoller.clearTestRolls()`.
    pub fn clear_test_rolls(&mut self) {
        self.test_rolls.clear();
    }

    /// Java `DiceRoller.rollDice(int)` / `rollDice(DiceCategory)`'s queue: test rolls are taken
    /// from the front; one larger than the die is dropped and the next is tried.
    fn take_test_roll(&mut self, category: &str, sides: u32) -> Option<i32> {
        let (_, list) = self.test_rolls.iter_mut().find(|(name, _)| name == category)?;
        while !list.is_empty() {
            let roll = list.remove(0);
            if roll <= sides as i32 {
                return Some(roll);
            }
        }
        None
    }

    /// Java `DiceRoller.addTestRoll(command, game, team)`: the command parsed by
    /// `DiceCategoryFactory.forCommandString`, queued under its category; nothing when it is
    /// no roll.
    pub fn add_test_roll_command(
        &mut self,
        command: &str,
        game: &crate::model::game::Game,
        team: &crate::model::team::Team,
    ) {
        use crate::model::dice_category_factory::DiceCategoryFactory;
        if let Some(category) = DiceCategoryFactory::for_command_string(command, game, team) {
            self.add_test_roll(category.name(), category.test_roll().unwrap_or(0));
        }
    }

    /// Java `DiceRoller.rollBlockDice(n)`, one die: `rollDice(new BlockDiceCategory())`.
    pub fn roll_block_die(&mut self) -> i32 {
        self.roll_category(crate::model::block_dice_category::NAME, 6)
    }

    /// Java `DiceRoller.rollScatterDirection()`: `rollDice(new DirectionDiceCategory())`.
    pub fn roll_scatter_direction(&mut self) -> i32 {
        self.roll_category(crate::model::direction_dice_category::NAME, 8)
    }

    /// Java `DiceRoller.rollDice(DiceCategory)`: the category's test rolls, then
    /// `rollDice(category.diceType())`.
    pub fn roll_category(&mut self, category: &str, dice_type: u32) -> i32 {
        if !self.test_rolls.is_empty() {
            if let Some(roll) = self.take_test_roll(category, dice_type) {
                return roll;
            }
        }
        self.die(dice_type)
    }

    /// Roll n-sided die (1..=sides) using rejection sampling.
    /// Java `DiceRoller.rollDice(int)`: the "General" test rolls first, then the die source.
    pub fn die(&mut self, sides: u32) -> i32 {
        if !self.test_rolls.is_empty() {
            if let Some(roll) = self.take_test_roll(GENERAL_DICE_CATEGORY, sides) {
                return roll;
            }
        }
        if let Some(source) = self.source.as_mut() {
            let result = source.get_die_roll(sides as i32);
            self.call_count += 1;
            if dice_trace_enabled() {
                eprintln!("DICE_TRACE pos={} sides={} result={}", self.call_count, sides, result);
            }
            return result;
        }
        let s = sides as u64;
        let threshold = u64::MAX - (u64::MAX % s);
        loop {
            let v = self.inner.next_u64();
            self.call_count += 1;
            if v < threshold {
                let result = (v % s + 1) as i32;
                if dice_trace_enabled() {
                    // Same format as the Java Xoshiro256StarStar -Dffb.diceTrace output
                    // so the two streams can be diffed directly.
                    eprintln!("DICE_TRACE pos={} sides={} result={}", self.call_count, sides, result);
                }
                if die_at_positions().contains(&self.call_count) {
                    eprintln!("DIE_AT {} BT:\n{}", self.call_count, std::backtrace::Backtrace::force_capture());
                }
                return result;
            }
        }
    }

    /// Roll a single d6 (1–6).
    /// 1:1 port of Java `DiceRoller.rollXCoordinate()`:
    ///
    /// ```java
    /// public int rollXCoordinate() {
    ///     return rollDice(26) - 1;
    /// }
    /// ```
    ///
    /// A d26 minus one, i.e. x in `[0, 25]` — the full pitch width, NOT `[1, 24]`. It exists as a
    /// named method here for the same reason it does in Java: two call sites (the BB2020 and
    /// BB2025 Throw-a-Rock steps) need the same die, and one of them had drifted to `die(24)`
    /// (BACKLOG D3) because the constant was written out by hand at each site.
    pub fn roll_x_coordinate(&mut self) -> i32 {
        self.die(26) - 1
    }

    pub fn d6(&mut self) -> i32 {
        self.die(6)
    }

    /// Roll two d6 (2–12).
    pub fn d6_two(&mut self) -> i32 {
        self.d6() + self.d6()
    }

    /// Roll weather: returns [die1, die2] so the client report can show both dice.
    /// 1:1 translation of Java getDiceRoller().rollWeather().
    pub fn roll_weather(&mut self) -> [i32; 2] {
        [self.d6(), self.d6()]
    }

    /// Roll a d8 (1–8).
    pub fn d8(&mut self) -> i32 {
        self.die(8)
    }

    /// Roll a d3 (1–3). Matches Java's getDieRoll(3).
    pub fn d3(&mut self) -> i32 {
        self.die(3)
    }

    /// Java `DiceRoller.rollGender()` :270-272: `rollDice(4)` -- `PlayerGender.fromOrdinal` (1 male,
    /// 2 female, 3 nonbinary, else neutral) for a Riotous Rookie.
    pub fn roll_gender(&mut self) -> i32 {
        self.die(4)
    }

    /// Roll riotous rookies count: returns [d3, d3].
    /// Java: `DiceRoller.rollRiotousRookies()` → `{ rollDice(3), rollDice(3) }`.
    pub fn roll_riotous_rookies(&mut self) -> [i32; 2] {
        [self.d3(), self.d3()]
    }

    /// Roll in range [0, n) using rejection sampling.
    pub fn range(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        // Equivalent to die(n) - 1; routed through die() so the call is counted and
        // traced like Java's Fortuna (e.g. the coin flip shows as a sides=2 roll).
        (self.die(n as u32) - 1) as usize
    }

    /// Flip a fair coin (uses range(2)).
    pub fn bool(&mut self) -> bool {
        self.range(2) == 0
    }

    /// Pick a random element from a non-empty slice.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            let idx = self.range(items.len());
            Some(&items[idx])
        }
    }
}

#[cfg(test)]
mod tests {
    /// 1:1 with Java `DiceRoller.rollXCoordinate() = rollDice(26) - 1`.
    ///
    /// BACKLOG D3: the BB2020 Throw-a-Rock step rolled `die(24)` here, yielding [1, 24] instead of
    /// [0, 25], with a comment citing Java for a line that does not exist. It had no parity effect
    /// — both die sizes consume one draw, and Java discards the coordinate into a client-side
    /// animation — which is exactly why it survived: nothing downstream could see it. The
    /// invariant is pinned here because this is the only place it is observable.
    #[test]
    fn roll_x_coordinate_is_a_d26_minus_one_covering_the_full_pitch_width() {
        let mut lo = i32::MAX;
        let mut hi = i32::MIN;
        for seed in 0u64..4000 {
            let x = GameRng::new(seed).roll_x_coordinate();
            assert!((0..=25).contains(&x), "seed {seed}: x={x} outside Java's [0, 25]");
            lo = lo.min(x);
            hi = hi.max(x);
        }
        // A d24 could never produce 0, and a `die(24)` result could never reach 25 — so pinning
        // both ends distinguishes this from the old mapping rather than merely bounding it.
        assert_eq!(lo, 0, "x must be able to reach 0; `die(24)` starts at 1");
        assert_eq!(hi, 25, "x must be able to reach 25; `die(24)` stops at 24");
    }

    /// DiceRoller.rollDice(int):45-53: General test rolls come first, a roll above the die is
    /// dropped and the next one tried; once the queue is empty the stream resumes untouched.
    #[test]
    fn general_test_rolls_come_first_and_oversized_ones_are_dropped() {
        let mut plain = GameRng::new(3);
        let expected = plain.d6();
        let mut rng = GameRng::new(3);
        rng.add_test_roll(GENERAL_DICE_CATEGORY, 9);
        rng.add_test_roll(GENERAL_DICE_CATEGORY, 4);
        assert_eq!(rng.d6(), 4);
        assert_eq!(rng.call_count, 0, "a test roll draws nothing from the stream");
        assert_eq!(rng.d6(), expected);
    }

    /// DiceRoller.rollDice(DiceCategory):73-85: the category's queue, then rollDice(diceType),
    /// which still reads the General queue.
    #[test]
    fn a_category_roll_reads_its_queue_then_the_general_one() {
        let mut rng = GameRng::new(3);
        rng.add_test_roll("Block", 6);
        rng.add_test_roll(GENERAL_DICE_CATEGORY, 2);
        assert_eq!(rng.roll_category("Block", 6), 6);
        assert_eq!(rng.roll_category("Block", 6), 2);
        rng.add_test_roll("Direction", 3);
        assert_eq!(rng.d8(), {
            let mut fresh = GameRng::new(3);
            fresh.d8()
        }, "a plain die never reads another category's queue");
        rng.clear_test_rolls();
        assert!(rng.test_rolls().is_empty());
    }

    struct Fixed(i32);
    impl DieSource for Fixed {
        fn get_die_roll(&mut self, sides: i32) -> i32 {
            self.0.min(sides)
        }
    }

    /// DiceRoller.rollDice(int):54: `fortuna.getDieRoll(pType)` once no test roll applies.
    #[test]
    fn a_source_replaces_the_seeded_stream() {
        let mut rng = GameRng::new(3);
        rng.set_source(Box::new(Fixed(5)));
        assert_eq!(rng.d6(), 5);
        assert_eq!(rng.d3(), 3);
        assert_eq!(rng.call_count, 2);
    }

    /// The x die consumes exactly one draw, which is why D3 could not desync the shared stream.
    #[test]
    fn roll_x_coordinate_consumes_exactly_one_draw() {
        let mut rng = GameRng::new(7);
        rng.roll_x_coordinate();
        assert_eq!(rng.call_count, 1);
    }

    use super::*;

    #[test]
    fn d6_in_range() {
        let mut rng = GameRng::new(42);
        for _ in 0..1000 {
            let r = rng.d6();
            assert!(r >= 1 && r <= 6, "d6 out of range: {r}");
        }
    }

    #[test]
    fn deterministic() {
        let mut a = GameRng::new(123);
        let mut b = GameRng::new(123);
        for _ in 0..100 {
            assert_eq!(a.d6(), b.d6());
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut a = GameRng::new(1);
        let mut b = GameRng::new(2);
        let seq_a: Vec<i32> = (0..20).map(|_| a.d6()).collect();
        let seq_b: Vec<i32> = (0..20).map(|_| b.d6()).collect();
        assert_ne!(seq_a, seq_b);
    }

    /// Verify sequence matches Java's Xoshiro256StarStar seeded with 1.
    /// Java Xoshiro256StarStar.java getDieRoll(6) sequence for seed=1:
    /// These expected values must be verified against Java output.
    #[test]
    fn xoshiro_seed1_d6_smoke() {
        let mut rng = GameRng::new(1);
        // Just check it runs and stays in range — exact values validated via parity
        let results: Vec<i32> = (0..10).map(|_| rng.d6()).collect();
        assert!(results.iter().all(|&r| r >= 1 && r <= 6));
    }

    #[test]
    fn range_in_bounds() {
        let mut rng = GameRng::new(99);
        for _ in 0..1000 {
            let r = rng.range(8);
            assert!(r < 8, "range(8) returned {r}");
        }
    }
}

