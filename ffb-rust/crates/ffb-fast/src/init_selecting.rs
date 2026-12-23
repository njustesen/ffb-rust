//! bb2025 `StepInitSelecting` (F6.2): `ffb-engine/src/step/bb2025/shared/step_init_selecting.rs`.
//!
//! Ported so far: the declaration of a plain MOVE (`Action::ActivatePlayer` with
//! `PlayerActionChoice::Move`), which parks the step on the move window, and the refusal of a
//! player that cannot be selected or an action already used this turn. Every other command and
//! `start` report themselves unported.
//!
//! Payload: the label to go to at the end, the action to dispatch ([`NO_ACTION`] = none), end
//! turn, end player action, force goto on dispatch (the five fields of the engine step's JSON).
//! The engine step's other fields live for one command only or belong to states that are not
//! entered (a chosen blitz target).

use crate::acting::Unported;
use crate::board::Slot;
use crate::enums::{ParamKey, PlayerAction};
use crate::limits;
use crate::machine::{Flow, Param, Recv};
use crate::moves::is_pass_block;
use crate::pstate::MOVING;
use crate::rules::{act, Action};
use crate::select::{apply_moving_activation_updates, change_player_action, check_for_staller};
use crate::stack::Entry;
use crate::state::Position;

pub const GOTO_ON_END: usize = 0;
pub const DISPATCH: usize = 1;
pub const END_TURN: usize = 2;
pub const END_PLAYER_ACTION: usize = 3;
pub const FORCE_GOTO: usize = 4;
/// `dispatch_player_action == None`.
pub const NO_ACTION: i16 = -1;

/// `interrupted_by_dump_off` (DUMP_OFF_PASS_BLOCK on): the moving player of a pass block is the
/// one a dump-off interrupted, and cannot be selected.
pub fn interrupted_by_dump_off(pos: &Position, slot: Slot) -> bool {
    is_pass_block(pos.g.turn_mode) && pos.board.state(slot).is_some_and(|ps| ps.base() == MOVING)
}

/// `handle_command`.
pub fn command(pos: &mut Position, e: &mut Entry, a: &Action) -> Flow {
    match a.kind {
        act::ACTIVATE => activate(pos, e, a.a as Slot, PlayerAction::from_u8(a.b as u8)),
        _ => Flow::Unported,
    }
}

/// The `Action::ActivatePlayer` arm for a choice that declares `declared` and nothing else.
fn activate(pos: &mut Position, e: &mut Entry, slot: Slot, declared: PlayerAction) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    // `skip_inactive_selection`: nothing changes, the step waits again.
    if !selectable || !limits::allows(pos, slot, Some(declared)) {
        return Flow::Continue;
    }
    if declared != PlayerAction::Move {
        return Flow::Unported;
    }
    match plain_move(pos, e, slot) {
        Ok(()) => Flow::Continue,
        Err(Unported(_)) => Flow::Unported,
    }
}

/// A plain MOVE declaration parks: no dispatch, the stalling check, the stand-up movement and
/// the move squares; the step then waits for the path or the deselect.
fn plain_move(pos: &mut Position, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    // `passState.reset()` (original bombardier, two bombs): pass state is not carried, and a
    // position that has it set is not entered.
    change_player_action(pos, slot, PlayerAction::Move, false)?;
    e.p[FORCE_GOTO] = 0;
    e.p[DISPATCH] = NO_ACTION;
    check_for_staller(pos)?;
    apply_moving_activation_updates(pos, slot, PlayerAction::Move)
}

/// `set_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = p.v as i16,
        // UpdatePersistence only queues a database update at `start`.
        _ => {}
    }
    Recv::Pass
}
