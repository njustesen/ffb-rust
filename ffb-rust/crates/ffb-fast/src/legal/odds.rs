//! Odds helpers for a search (12-27, `docs/fast/SEARCH_API.md`, "Odds helpers"): thin wrappers
//! over the rules functions the steps themselves call, so a helper's number is the number the
//! step rolls against in the same position. `legal()` computes none of these (it lists codes
//! and tries the rest; it never reads a target number), so they cost nothing unless called.
//! Not on any hot path; no allocation.
//!
//! What they leave out: re-rolls and skills that are a choice (a helper answers for the roll as
//! the position stands, before any re-roll, Pro, Brawler or a modifying-skill question), and the
//! modifiers that only a step's own flow sets (Dauntless, Horns and Juggernaut-like effects at
//! the block, the pass's interception).

use crate::board::Slot;
use crate::geom::Coord;
use crate::state::{stat, Position};

/// The block dice of the acting player against `defender` as `StepBlockRoll` rolls them
/// (`ServerUtilBlock::total_block_dice`, no successful Dauntless): positive, the attacker
/// chooses among that many dice; negative, the defender chooses among `-n`. Uses the acting
/// player of the position (set him first when asking for another attacker on a copy).
pub fn block_dice(pos: &Position, defender: Slot) -> i32 {
    crate::steps::block_roll::total_block_dice_against(pos, defender, false, false)
}

/// The minimum d6 of a ball pass by `thrower` to the square `to` (`PassMechanic::minimum_roll`
/// with `PassModifierFactory`'s modifiers): `None` out of range; `Some(0)` for a thrower
/// without a passing ability (every pass fumbles). The roll succeeds (accurate) on this or
/// more, a natural 1 always fails ([`p_skill_roll`]). Interceptions and the catch are apart.
pub fn pass_minimum(pos: &Position, thrower: Slot, to: Coord) -> Option<i32> {
    let d = crate::passing::find_passing_distance(pos, thrower, to)?;
    let modifiers = crate::passing::pass_modifiers(pos, thrower, d);
    Some(crate::passing::pass_minimum_roll(pos.players[thrower as usize].stats[stat::PA] as i32, d, modifiers))
}

/// The minimum d6 of a catch by `catcher` as `StepCatchScatterThrowIn` rolls it: agility plus
/// the catch modifiers, at least 2. `accurate`: the ball comes from an accurate pass (Diving
/// Catch helps); otherwise a hand-off (`CATCH_HAND_OFF`, no scatter modifier).
pub fn catch_minimum(pos: &Position, catcher: Slot, accurate: bool) -> i32 {
    use crate::steps::catch_scatter_throw_in::{catch_modifiers, mode};
    let m = if accurate { mode::CATCH_ACCURATE_PASS } else { mode::CATCH_HAND_OFF };
    (pos.players[catcher as usize].stats[stat::AG] as i32 + catch_modifiers(pos, catcher, m)).max(2)
}

/// The 2d6 total that breaks the armour of `victim` when `fouler` fouls him: his armour less
/// the net foul assists (`UtilPlayer::find_offensive_foul_assists` less the defensive ones);
/// the armour breaks on this total or more (`injury::armour_roll`). Dirty Player, Sneaky Git
/// and the referee are apart (the foul's own steps).
pub fn foul_armour_target(pos: &Position, fouler: Slot, victim: Slot) -> i32 {
    pos.av(victim) as i32 - crate::injury::net_foul_assists(pos, fouler, victim)
}

/// The chance that a skill roll with this minimum succeeds (`skill_roll_successful`: a 6
/// always, a 1 never). A minimum of 0 (no passing ability) answers 0.
pub fn p_skill_roll(minimum: i32) -> f64 {
    if minimum <= 0 {
        return 0.0;
    }
    let wins = (7 - minimum.clamp(2, 6)) as f64;
    wins / 6.0
}

/// The chance that 2d6 total `target` or more.
pub fn p_2d6_at_least(target: i32) -> f64 {
    let mut n = 0;
    for a in 1..=6 {
        for b in 1..=6 {
            if a + b >= target {
                n += 1;
            }
        }
    }
    n as f64 / 36.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::SkillSet;

    fn rig() -> Position {
        let mut pos = Position::blank();
        for (s, x) in [(0u8, 10i8), (32, 11)] {
            pos.board.set_coord(s, Coord::new(x, 7));
            pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
            pos.players[s as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        }
        pos.g.home_playing = true;
        pos.acting.slot = 0;
        pos
    }

    #[test]
    fn the_odds_helpers_read_the_steps_numbers() {
        let mut pos = rig();
        assert_eq!(block_dice(&pos, 32), 1);
        pos.players[0].stats[stat::ST] = 4;
        assert_eq!(block_dice(&pos, 32), 2);
        pos.players[0].stats[stat::ST] = 2;
        assert_eq!(block_dice(&pos, 32), -2);
        // Pass: PA 4, marked by one opponent (+1), a quick pass (the range table's +0).
        let q = pass_minimum(&pos, 0, Coord::new(8, 7)).unwrap();
        assert_eq!(q, crate::passing::pass_minimum_roll(4, crate::passing::QUICK_PASS, 1));
        assert_eq!(pass_minimum(&pos, 0, Coord::new(0, 0)).is_some(), crate::passing::pass_distance(&pos, Coord::new(10, 7), Coord::new(0, 0)).is_some());
        // Catch: AG 3, one tackle zone.
        assert_eq!(catch_minimum(&pos, 0, false), 4);
        // Foul: AV 9, no assists.
        assert_eq!(foul_armour_target(&pos, 0, 32), 9);
        assert_eq!(p_skill_roll(4), 0.5);
        assert_eq!(p_skill_roll(1), 5.0 / 6.0);
        assert_eq!(p_skill_roll(7), 1.0 / 6.0);
        assert_eq!(p_skill_roll(0), 0.0);
        assert_eq!(p_2d6_at_least(7), 21.0 / 36.0);
        assert_eq!(p_2d6_at_least(2), 1.0);
        assert_eq!(p_2d6_at_least(13), 0.0);
    }
}
