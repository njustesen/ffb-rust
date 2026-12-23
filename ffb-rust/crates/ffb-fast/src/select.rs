//! Helpers of the activation (F6.2): `ffb-engine/src/step/bb2025/shared/step_init_selecting.rs`
//! `apply_moving_activation_updates` and `check_for_staller`, with `stalling_extension.rs`
//! `is_considered_stalling` (its route search as a breadth-first search).
//!
//! Not carried: the `stallerDetected` report (recorder, F17). Unported, each named where it is
//! met: a Squig Rage carrier, I'll Carry You partners, and the route search of guard 4 in a
//! kick-off return or when it hangs on a trap door square.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::enums::{PlayerAction, TurnMode};
use crate::geom::{Coord, FIELD_WIDTH};
use crate::moves::{adjacent_with_tacklezones, is_moving, is_next_move_going_for_it, update_move_squares};
use crate::props::prop;
use crate::pstate::MOVING;
use crate::state::{ap, opt, stat, Position};

/// `StepInitSelecting::apply_moving_activation_updates(game, player, action)`: a standing-up
/// player that stands for free or has MA 3 or more is shown MOVING at once; a stand-up that is
/// not free spends `min(3, MA)` of the move and may leave only a rush; then the move squares.
pub fn apply_moving_activation_updates(pos: &mut Position, slot: Slot, action: PlayerAction) -> Result<(), Unported> {
    let standing_up = pos.acting.flag(ap::STANDING_UP);
    if !is_moving(action) && !standing_up {
        return Ok(());
    }
    if standing_up {
        let p = &pos.players[slot as usize];
        let has_free = p.has_prop(prop::CAN_STAND_UP_FOR_FREE);
        let ma = p.stats[stat::MA] as i16;
        if has_free || ma >= 3 {
            if let Some(ps) = pos.board.state(slot) {
                pos.board.set_state(slot, ps.change_base(MOVING));
            }
        }
        if !has_free {
            pos.acting.current_move = ma.min(3);
            let rush = is_next_move_going_for_it(pos);
            pos.acting.set_flag(ap::GOES_FOR_IT, rush);
        }
    }
    update_move_squares(pos, pos.acting.flag(ap::JUMPING))
}

/// `util_server_steps::change_player_action(game, player, action, jumping)` for a player: the
/// acting-player change, then the move squares. (The report and the dice decorations are not
/// carried.)
pub fn change_player_action(pos: &mut Position, slot: Slot, action: PlayerAction, jumping: bool) -> Result<(), Unported> {
    crate::acting::change_acting_player(pos, slot, action, jumping)?;
    update_move_squares(pos, jumping)
}

/// [`change_player_action`] for a caller that goes on to
/// [`apply_moving_activation_updates`] with a moving action, having touched neither the acting
/// player's slot nor the move squares in between: the acting-player change, and of the move
/// squares only the unported answer.
///
/// Why that is the same: `update_move_squares` does nothing without an acting player and else
/// starts by clearing the squares. `apply_moving_activation_updates` with a moving action
/// always ends in `update_move_squares` for the same acting player, so whatever this call
/// would have written is cleared and written again there (or, without an acting player,
/// neither call writes). What is left of this call is whether it reports itself unported,
/// which `moves::move_squares_unported` answers by the same checks in the same order.
pub fn change_player_action_before_moving_updates(
    pos: &mut Position,
    slot: Slot,
    action: PlayerAction,
    jumping: bool,
) -> Result<(), Unported> {
    debug_assert!(is_moving(action));
    crate::acting::change_acting_player(pos, slot, action, jumping)?;
    crate::moves::move_squares_unported(pos, jumping)
}

/// `UtilPlayer::has_ball`.
pub fn has_ball(pos: &Position, slot: Slot) -> bool {
    let c = pos.board.coord(slot);
    pos.g.ball_in_play && !pos.g.ball_moving && c != Coord::NONE && pos.g.ball == c
}

/// `StallingExtension::is_considered_stalling`: the player carries the ball, rolls nothing at
/// activation, is not marked, and has an open path to the end zone.
pub fn is_considered_stalling(pos: &Position, slot: Slot) -> Result<bool, Unported> {
    if !has_ball(pos, slot) {
        return Ok(false);
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::APPLIES_CONFUSION)
        || p.has_prop(prop::NEEDS_TO_ROLL_FOR_ACTION_BLOCKING_IS_EASIER)
        || p.has_prop(prop::NEEDS_TO_ROLL_FOR_ACTION_BUT_KEEPS_TACKLEZONE)
        || p.has_prop(prop::BECOMES_IMMOVABLE)
    {
        return Ok(false);
    }
    if p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return Err(Unported("squig rage carrier stalling"));
    }
    if adjacent_with_tacklezones(pos, !is_home_slot(slot), pos.board.coord(slot)) > 0 {
        return Ok(false);
    }
    // `is_on_field` of the search is the home half in this mode.
    if pos.g.turn_mode == TurnMode::KickoffReturn {
        return Err(Unported("stalling route search in a kick-off return"));
    }
    // `Position` holds no trap doors; the engine makes them on two squares only. The search is
    // decided when it ends alike with and without them.
    let open = open_path_to_endzone(pos, slot, false);
    if open != open_path_to_endzone(pos, slot, true) {
        return Err(Unported("stalling route search past a trap door square"));
    }
    Ok(open)
}

/// Guard 4, `hasOpenPathToEndzone`: `PathFinderWithPassBlockSupport::get_shortest_path_for_player
/// (game, end zone squares, player, 0)` is a path of at least one square.
///
/// The engine's search is an A* whose estimate (the steps to the nearest end zone square) never
/// overestimates and never drops by more than a step's cost, so it finds a path exactly when
/// the shortest one is no longer than the player's movement: a breadth-first search says the
/// same. A square is closed to it when a player stands there; it is not entered when it is next
/// to an opponent with tackle zones or is a trap door, unless it is an end zone square. (The
/// ball's square is the start. An opponent with tackle zones next to the start ends the search:
/// guard 3.) `trap_doors`: the two squares of the Treacherous Trapdoor hold one.
fn open_path_to_endzone(pos: &Position, slot: Slot, trap_doors: bool) -> bool {
    const SQUARES: usize = FIELD_WIDTH as usize * 15;
    let home = is_home_slot(slot);
    // The end zone the player attacks: ENDZONE_AWAY (x 25) for a home player.
    let target_x = if home { FIELD_WIDTH - 1 } else { 0 };
    let start = pos.board.coord(slot);
    if !start.is_on_pitch() || start.x == target_x {
        // Not on the field, or the empty path of a carrier in the end zone.
        return false;
    }
    if adjacent_with_tacklezones(pos, !home, start) > 0 {
        return false;
    }
    let max_distance = pos.players[slot as usize].stats[stat::MA] as i32;
    let mut distance = [-1i16; SQUARES];
    let mut queue = [0u16; SQUARES];
    let (mut head, mut tail) = (0, 1);
    distance[start.index()] = 0;
    queue[0] = start.index() as u16;
    while head < tail {
        let at = Coord::from_index(queue[head] as usize);
        head += 1;
        let d = distance[at.index()] as i32;
        if d >= max_distance {
            // Every square still queued is as far or farther.
            return false;
        }
        for n in at.neighbours() {
            if !n.is_on_pitch() || distance[n.index()] >= 0 || pos.board.player_at(n) != NO_SLOT {
                continue;
            }
            if n.x == target_x {
                return true;
            }
            let trap_door = trap_doors && crate::steps::trap_door::TRAP_DOOR_SQUARES.contains(&n);
            if trap_door || adjacent_with_tacklezones(pos, !home, n) > 0 {
                continue;
            }
            distance[n.index()] = (d + 1) as i16;
            queue[tail] = n.index() as u16;
            tail += 1;
        }
    }
    false
}

/// `StepInitSelecting::check_for_staller`.
pub fn check_for_staller(pos: &mut Position) -> Result<(), Unported> {
    let slot = pos.acting.slot;
    if slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::CAN_CARRY_PARTNER) {
        return Err(Unported("pick-up partners"));
    }
    if pos.g.options & opt::ENABLE_STALLING_CHECK == 0 || pos.g.stalling {
        return Ok(());
    }
    if slot == NO_SLOT || !is_considered_stalling(pos, slot)? {
        return Ok(());
    }
    pos.g.stalling = true;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pstate::{PState, PRONE, STANDING};

    fn place(pos: &mut Position, slot: Slot, x: i8, y: i8, state: u32) {
        pos.board.set_coord(slot, Coord::new(x, y));
        pos.board.set_state(slot, PState(state));
    }

    /// A standing carrier of movement `ma` on (x, y).
    fn carrier(slot: Slot, x: i8, y: i8, ma: u8) -> Position {
        let mut pos = Position::blank();
        place(&mut pos, slot, x, y, STANDING);
        pos.players[slot as usize].stats[stat::MA] = ma as _;
        pos.g.ball = Coord::new(x, y);
        pos.g.ball_in_play = true;
        pos
    }

    fn stalling(pos: &Position, slot: Slot) -> Option<bool> {
        is_considered_stalling(pos, slot).ok()
    }

    /// stalling_extension.rs `is_considered_stalling_false_without_ball`,
    /// `is_considered_stalling_false_when_adjacent_opponent_with_tz`,
    /// `carrier_already_in_the_endzone_is_not_stalling`.
    #[test]
    fn the_guards_of_the_engine_tests() {
        let mut pos = carrier(3, 5, 5, 6);
        pos.g.ball = Coord::new(9, 9);
        assert_eq!(stalling(&pos, 3), Some(false));
        let mut pos = carrier(3, 5, 5, 6);
        place(&mut pos, 40, 6, 5, STANDING);
        assert_eq!(stalling(&pos, 3), Some(false));
        assert_eq!(stalling(&carrier(3, 25, 7, 6), 3), Some(false));
        assert_eq!(stalling(&carrier(3, 21, 7, 6), 3), Some(true));
    }

    /// The path is no longer than the movement, towards the end zone the player attacks.
    #[test]
    fn the_end_zone_is_within_the_movement() {
        assert_eq!(stalling(&carrier(3, 19, 7, 6), 3), Some(true));
        assert_eq!(stalling(&carrier(3, 18, 7, 6), 3), Some(false));
        assert_eq!(stalling(&carrier(3, 5, 7, 6), 3), Some(false));
        assert_eq!(stalling(&carrier(3, 24, 7, 0), 3), Some(false));
        // An away player attacks x 0.
        assert_eq!(stalling(&carrier(40, 6, 7, 6), 40), Some(true));
        assert_eq!(stalling(&carrier(40, 7, 7, 6), 40), Some(false));
        assert_eq!(stalling(&carrier(40, 19, 7, 6), 40), Some(false));
        // Not in a kick-off return (the search's field is the home half there).
        let mut pos = carrier(3, 21, 7, 6);
        pos.g.turn_mode = TurnMode::KickoffReturn;
        assert_eq!(stalling(&pos, 3), None);
    }

    /// Players close their squares; opposing tackle zones close theirs, but not an end zone
    /// square.
    #[test]
    fn players_and_tackle_zones_close_squares() {
        // A line of opponents whose tackle zones cover the whole column x 23.
        let wall = |state: u32| {
            let mut pos = carrier(3, 21, 7, 6);
            for (i, y) in [1, 4, 7, 10, 13].into_iter().enumerate() {
                place(&mut pos, 40 + i as Slot, 24, y, state);
            }
            pos
        };
        assert_eq!(stalling(&wall(STANDING), 3), Some(false));
        // Prone, they only stand in the way.
        assert_eq!(stalling(&wall(PRONE), 3), Some(true));
        // Team-mates have no tackle zones for him: around them.
        let mut pos = carrier(3, 21, 7, 7);
        for (i, y) in (3..=11).enumerate() {
            place(&mut pos, 4 + i as Slot, 22, y, STANDING);
        }
        assert_eq!(stalling(&pos, 3), Some(false));
        pos.players[3].stats[stat::MA] = 8;
        assert_eq!(stalling(&pos, 3), Some(true));
        // The one end zone square left lies in a tackle zone: it is entered all the same.
        let mut pos = carrier(3, 24, 0, 1);
        place(&mut pos, 40, 25, 0, PRONE);
        place(&mut pos, 41, 25, 2, STANDING);
        assert_eq!(stalling(&pos, 3), Some(true));
        // The same square with a player on it is closed.
        place(&mut pos, 42, 25, 1, PRONE);
        assert_eq!(stalling(&pos, 3), Some(false));
    }

    /// A route that is only short enough over a trap door square is not decided.
    #[test]
    fn a_route_over_a_trap_door_square_is_not_decided() {
        let mut pos = carrier(3, 18, 14, 7);
        assert_eq!(stalling(&pos, 3), Some(true));
        place(&mut pos, 40, 19, 14, PRONE);
        assert_eq!(stalling(&pos, 3), None);
        pos.players[3].stats[stat::MA] = 8;
        assert_eq!(stalling(&pos, 3), Some(true));
        pos.players[3].stats[stat::MA] = 6;
        assert_eq!(stalling(&pos, 3), Some(false));
    }
}
