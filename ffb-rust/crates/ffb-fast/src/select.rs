//! Helpers of the activation (F6.2): `ffb-engine/src/step/bb2025/shared/step_init_selecting.rs`
//! `apply_moving_activation_updates` and `check_for_staller`, with guards 1 to 3 of
//! `stalling_extension.rs` `is_considered_stalling`.
//!
//! Not carried: the `stallerDetected` report (recorder, F17). Unported, each named where it is
//! met: the route search of guard 4 (F13), a Squig Rage carrier, I'll Carry You partners.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::enums::PlayerAction;
use crate::geom::Coord;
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
    Err(Unported("stalling route search"))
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
