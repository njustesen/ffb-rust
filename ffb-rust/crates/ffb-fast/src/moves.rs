//! Movement queries (F6.2): `ffb-model/src/util/util_player.rs` `find_tacklezones`,
//! `find_adjacent_players_with_tacklezones`, `is_next_move_possible`, `has_move_left`,
//! `is_next_move_going_for_it`.

use crate::acting::acted;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::enums::TurnMode;
use crate::geom::Coord;
use crate::props::prop;
use crate::state::{ap, stat, Position};

/// `TurnMode::is_pass_block`.
#[inline]
pub fn is_pass_block(m: TurnMode) -> bool {
    matches!(m, TurnMode::PassBlock | TurnMode::DumpOffPassBlock)
}

/// `find_adjacent_players_with_tacklezones(game, team, coord, false).len()`: players of the
/// home (or away) team on the squares next to `coord` whose state has tackle zones.
pub fn adjacent_with_tacklezones(pos: &Position, home_team: bool, coord: Coord) -> u8 {
    let mut n = 0;
    for c in coord.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT && is_home_slot(s) == home_team && pos.board.state(s).is_some_and(|st| st.has_tacklezones()) {
            n += 1;
        }
    }
    n
}

/// `find_tacklezones(game, player)`: opposing players with tackle zones next to the player.
pub fn find_tacklezones(pos: &Position, s: Slot) -> u8 {
    let c = pos.board.coord(s);
    if c == Coord::NONE {
        return 0;
    }
    adjacent_with_tacklezones(pos, !is_home_slot(s), c)
}

/// `has_move_left`.
pub fn has_move_left(pos: &Position, jumping: bool) -> bool {
    let a = &pos.acting;
    if a.slot == NO_SLOT {
        return false;
    }
    if !pos.board.state(a.slot).is_some_and(|s| s.is_able_to_move()) {
        return false;
    }
    let p = &pos.players[a.slot as usize];
    match pos.g.turn_mode {
        TurnMode::KickoffReturn | TurnMode::PassBlock | TurnMode::DumpOffPassBlock => {
            if jumping {
                a.current_move < 2
            } else {
                a.current_move < 3
            }
        }
        _ => {
            let mut extra_move = 0;
            if a.flag(ap::GOES_FOR_IT) {
                extra_move = 2;
                if p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI) {
                    extra_move += 1;
                }
                if p.has_unused_prop(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
                    extra_move += 1;
                }
                if jumping {
                    extra_move -= 1;
                }
            }
            a.current_move < p.stats[stat::MA] as i16 + extra_move
        }
    }
}

/// `is_next_move_possible`.
pub fn is_next_move_possible(pos: &Position, jumping: bool) -> bool {
    !pos.acting.flag(ap::HELD_IN_PLACE) && has_move_left(pos, jumping)
}

/// `is_next_move_going_for_it`.
pub fn is_next_move_going_for_it(pos: &Position) -> bool {
    let a = &pos.acting;
    if a.slot == NO_SLOT {
        return false;
    }
    if pos.g.turn_mode == TurnMode::KickoffReturn || is_pass_block(pos.g.turn_mode) {
        return false;
    }
    let p = &pos.players[a.slot as usize];
    let ma = p.stats[stat::MA] as i16;
    if a.flag(ap::STANDING_UP) && !acted(pos) && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
        3 >= ma
    } else if a.flag(ap::JUMPING) {
        a.current_move + 1 >= ma
    } else {
        a.current_move >= ma
    }
}
