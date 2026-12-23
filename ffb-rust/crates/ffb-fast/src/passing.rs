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
        // `find_opposing_disturbing_presences`: the count picks the modifier (1 to 11).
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
            sum += dp;
        }
    }
    if thrower != NO_SLOT && pos.players[thrower as usize].has_skill(SkillId::StrongArm) {
        sum -= 1;
    }
    sum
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
