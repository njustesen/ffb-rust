//! The passing range table and the throw team-mate roll (`ffb-mechanics` bb2025
//! `PassMechanic` / `TtmMechanic`, `PassModifierFactory` with `ttm = true`).

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::enums::{SkillId, Weather};
use crate::geom::Coord;
use crate::moves::adjacent_with_tacklezones;
use crate::props::prop;
use crate::state::{stat, Position};

/// bb2025 `PassMechanic::throwing_range_table`: row = the y distance, column = the x distance
/// (two characters a square).
const RANGE: [&[u8]; 14] = [
    b"T Q Q Q S S S L L L L B B B",
    b"Q Q Q Q S S S L L L L B B B",
    b"Q Q Q S S S S L L L L B B B",
    b"Q Q S S S S S L L L B B B  ",
    b"S S S S S S L L L L B B B  ",
    b"S S S S S L L L L B B B    ",
    b"S S S S L L L L L B B B    ",
    b"L L L L L L L L B B B      ",
    b"L L L L L L L B B B B      ",
    b"L L L L L B B B B B        ",
    b"L L L B B B B B B          ",
    b"B B B B B B B              ",
    b"B B B B B                  ",
    b"B B B                      ",
];

/// `find_passing_distance(game, from, to, true)` for a thrown team-mate: the distance's
/// `modifier_2020` (quick pass 0, short pass 1), `None` out of range (a long pass and a long
/// bomb are out of range for a team-mate, as is the thrower's own square).
pub fn ttm_distance(from: Coord, to: Coord) -> Option<i32> {
    if from.is_none() || to.is_none() {
        return None;
    }
    let dy = (to.y as i32 - from.y as i32).unsigned_abs() as usize;
    let dx = (to.x as i32 - from.x as i32).unsigned_abs() as usize;
    if dy >= 14 || dx >= 14 {
        return None;
    }
    let row = RANGE[dy];
    if dx * 2 >= row.len() {
        return None;
    }
    match row[dx * 2] {
        b'Q' => Some(0),
        b'S' => Some(1),
        _ => None,
    }
}

/// The sum of the pass modifiers of a team-mate throw (`PassModifierFactory::find_modifiers`
/// with the skill modifiers; BB2025 has no cards): Very Sunny +1, the tackle zones on the
/// thrower (never ignored for a team-mate), the opposing Disturbing Presences within three
/// squares, Strong Arm -1.
pub fn ttm_modifiers(pos: &Position, thrower: Slot) -> i32 {
    let mut sum = 0;
    if pos.g.weather == Weather::VerySunny {
        sum += 1;
    }
    let at = pos.board.coord(thrower);
    let home = is_home_slot(thrower);
    if at.is_some() {
        // `find_tacklezone_players`: the count picks the modifier of that value (1 to 8).
        sum += adjacent_with_tacklezones(pos, !home, at) as i32;
        sum += disturbing_presences(pos, thrower);
    }
    if thrower != NO_SLOT && pos.players[thrower as usize].has_skill(SkillId::StrongArm) {
        sum -= 1;
    }
    sum
}

/// `find_opposing_disturbing_presences` as a modifier: the opposing players on the pitch with
/// Disturbing Presence within three squares of `slot`; the count picks the modifier of that
/// value (1 to 11), so a count above 11 adds nothing. 0 for a player without a square.
pub fn disturbing_presences(pos: &Position, slot: Slot) -> i32 {
    let at = pos.board.coord(slot);
    if !at.is_some() {
        return 0;
    }
    let home = is_home_slot(slot);
    let mut dp = 0;
    let mut s = 0;
    while s < SLOTS {
        let c = pos.board.coord(s as Slot);
        if is_home_slot(s as Slot) != home
            && c.is_on_pitch()
            && pos.players[s].has_prop(prop::INFLICTS_DISTURBING_PRESENCE)
            && at.distance_in_steps(c) <= 3
        {
            dp += 1;
        }
        s += 1;
    }
    if dp <= 11 {
        dp
    } else {
        0
    }
}

/// The passing distances as `PassingDistance::modifier_2020` gives them, which is also the
/// value of the PASSING_DISTANCE parameter here.
pub const QUICK_PASS: i32 = 0;
pub const SHORT_PASS: i32 = 1;
pub const LONG_PASS: i32 = 2;
pub const LONG_BOMB: i32 = 3;
/// `PassingDistance::PassToPartner` (its discriminant, the PASSING_DISTANCE value): no range
/// modifier ([`distance_modifier`]).
pub const PASS_TO_PARTNER: i32 = 4;

/// `PassingDistance::modifier_2020` of a distance.
#[inline]
pub const fn distance_modifier(distance: i32) -> i32 {
    if distance == PASS_TO_PARTNER {
        0
    } else {
        distance
    }
}

/// bb2025 `PassMechanic::find_passing_distance(game, from, to, false)` of a pass by `thrower`
/// to `to`: [`pass_distance`], or PASS_TO_PARTNER for a pass in range that is no bomb (the
/// acting player's action) from the Working in Tandem "pass" twin to the "block" twin on `to`
/// (`UtilPlayer::is_passing_to_partner`).
pub fn find_passing_distance(pos: &Position, thrower: Slot, to: Coord) -> Option<i32> {
    use crate::state::tandem;
    let d = pass_distance(pos, pos.board.coord(thrower), to)?;
    // `PlayerAction::is_bomb`: the bomb, or an action that delegates to it.
    let bomb = matches!(pos.acting.action, Some(crate::enums::PlayerAction::ThrowBomb | crate::enums::PlayerAction::AllYouCanEat));
    if !bomb && pos.players[thrower as usize].tandem == tandem::PASS {
        let target = pos.board.player_at(to);
        if target != crate::board::NO_SLOT && pos.players[target as usize].tandem == tandem::BLOCK {
            return Some(PASS_TO_PARTNER);
        }
    }
    Some(d)
}

/// `base_find_passing_distance(game, from, to, false)`: the range table, and no long pass or
/// long bomb in a blizzard. `None`: out of range (the thrower's own square too).
pub fn pass_distance(pos: &Position, from: Coord, to: Coord) -> Option<i32> {
    if from.is_none() || to.is_none() {
        return None;
    }
    let dy = (to.y as i32 - from.y as i32).unsigned_abs() as usize;
    let dx = (to.x as i32 - from.x as i32).unsigned_abs() as usize;
    if dy >= 14 || dx >= 14 {
        return None;
    }
    let row = RANGE[dy];
    if dx * 2 >= row.len() {
        return None;
    }
    let d = match row[dx * 2] {
        b'Q' => QUICK_PASS,
        b'S' => SHORT_PASS,
        b'L' => LONG_PASS,
        b'B' => LONG_BOMB,
        _ => return None,
    };
    if pos.g.weather == Weather::Blizzard && d >= LONG_PASS {
        return None;
    }
    Some(d)
}

/// The sum of the pass modifiers of a ball pass over `distance` (`PassModifierFactory`:
/// `find_modifiers` and `find_skill_modifiers`, not a team-mate; BB2025 has no cards): Very
/// Sunny +1, the tackle zones on the thrower (unless he ignores them when passing), the
/// opposing Disturbing Presences, Accurate -1 on a quick or short pass, Cannoneer -1 on a long
/// pass or long bomb. The distance's own modifier is not in the sum.
pub fn pass_modifiers(pos: &Position, thrower: Slot, distance: i32) -> i32 {
    let mut sum = 0;
    if pos.g.weather == Weather::VerySunny {
        sum += 1;
    }
    let p = &pos.players[thrower as usize];
    let at = pos.board.coord(thrower);
    if at.is_some() && !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_PASSING) {
        sum += adjacent_with_tacklezones(pos, !is_home_slot(thrower), at) as i32;
    }
    sum += disturbing_presences(pos, thrower);
    if p.has_skill(SkillId::Accurate) && distance <= SHORT_PASS {
        sum -= 1;
    }
    if p.has_skill(SkillId::Cannoneer) && (distance == LONG_PASS || distance == LONG_BOMB) {
        sum -= 1;
    }
    sum
}

/// bb2025 `PassMechanic::minimum_roll`: 0 for a thrower without a passing ability.
pub fn pass_minimum_roll(pa: i32, distance: i32, modifier_sum: i32) -> i32 {
    if pa > 0 {
        (pa + distance_modifier(distance) + modifier_sum).max(2)
    } else {
        0
    }
}

/// `PassResult` of a ball pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PassOutcome {
    Accurate,
    Inaccurate,
    Fumble,
    /// A natural 1 of a thrower who does not drop fumbles.
    SavedFumble,
}

/// bb2025 `PassMechanic::evaluate_pass` on the newest revision (a modified 1 is inaccurate).
pub fn evaluate_pass(pa: i32, dont_drop_fumbles: bool, roll: i32, distance: i32, modifier_sum: i32) -> PassOutcome {
    if pa <= 0 {
        return PassOutcome::Fumble;
    }
    let after = roll - modifier_sum - distance_modifier(distance);
    if roll == 1 {
        if dont_drop_fumbles {
            PassOutcome::SavedFumble
        } else {
            PassOutcome::Fumble
        }
    } else if roll == 6 || after >= pa {
        PassOutcome::Accurate
    } else if after <= 0 {
        PassOutcome::Fumble
    } else {
        PassOutcome::Inaccurate
    }
}

/// `ffb_model::util::passing::can_intercept`: the ruler of width 1.74 from the thrower to the
/// target covers the interceptor's square, which is nearer to both ends than they are to each
/// other.
pub fn can_intercept(thrower: Coord, target: Coord, interceptor: Coord) -> bool {
    let rx = (target.x as i32 - thrower.x as i32) as f64;
    let ry = (target.y as i32 - thrower.y as i32) as f64;
    let ix = (interceptor.x as i32 - thrower.x as i32) as f64;
    let iy = (interceptor.y as i32 - thrower.y as i32) as f64;
    let a = (rx - ix) * (rx - ix) + (ry - iy) * (ry - iy);
    let b = ix * ix + iy * iy;
    let c = rx * rx + ry * ry;
    let d1 = (ry * (ix + 0.5) - rx * (iy + 0.5)).abs();
    let d2 = (ry * (ix + 0.5) - rx * (iy - 0.5)).abs();
    let d3 = (ry * (ix - 0.5) - rx * (iy + 0.5)).abs();
    let d4 = (ry * (ix - 0.5) - rx * (iy - 0.5)).abs();
    let d_min = d1.min(d2).min(d3).min(d4);
    c > a && c > b && 1.74 > (2.0 * d_min / c.sqrt())
}

/// `PassResult` of a thrown team-mate, as `PassResultParam` carries it
/// (`ffb_model::enums::PassResult` discriminants are mapped by the bridge's names).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TtmResult {
    Complete,
    Inaccurate,
    Fumble,
}

/// `evaluate_ttm_pass_bb2025`.
pub fn evaluate_ttm(can_pass: bool, pos: &Position, thrower: Slot, roll: i32, modifier_sum: i32) -> TtmResult {
    let pa = pos.players[thrower as usize].stats[stat::PA] as i32;
    if !can_pass || pa <= 0 {
        return TtmResult::Fumble;
    }
    if roll == 1 {
        return TtmResult::Fumble;
    }
    let after = roll - modifier_sum;
    if roll == 6 || after >= pa {
        TtmResult::Complete
    } else if after <= 1 {
        TtmResult::Fumble
    } else {
        TtmResult::Inaccurate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// pass_mechanic.rs `base_find_passing_distance` with `throw_team_mate`: quick and short
    /// only.
    #[test]
    fn a_team_mate_is_thrown_a_quick_or_a_short_pass() {
        let from = Coord::new(10, 7);
        assert_eq!(ttm_distance(from, from), None);
        assert_eq!(ttm_distance(from, Coord::new(11, 7)), Some(0));
        assert_eq!(ttm_distance(from, Coord::new(13, 7)), Some(0));
        assert_eq!(ttm_distance(from, Coord::new(14, 7)), Some(1));
        assert_eq!(ttm_distance(from, Coord::new(16, 7)), Some(1));
        assert_eq!(ttm_distance(from, Coord::new(17, 7)), None);
        assert_eq!(ttm_distance(from, Coord::new(10, 1)), Some(1));
        assert_eq!(ttm_distance(from, Coord::new(10, 0)), None);
        assert_eq!(ttm_distance(from, Coord::new(7, 4)), Some(1));
        assert_eq!(ttm_distance(from, Coord::new(8, 5)), Some(0));
        assert_eq!(ttm_distance(Coord::NONE, from), None);
        assert_eq!(ttm_distance(from, Coord::new(25, 7)), None);
    }
}
