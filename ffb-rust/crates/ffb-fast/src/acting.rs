//! The acting-player change (F6.2): `ffb-engine/src/step/util_server_steps.rs`
//! `change_acting_player` with `retire_old_acting_player`, `cleanup_granted_skills_on_deselect`,
//! `reset_blocked_and_moving_players`, and `ActingPlayer::set_player` / `set_standing_up` /
//! `set_jumping` of `ffb-model/src/model/acting_player.rs`.
//!
//! Not carried here: the report and sound of `change_player_action` (recorder, F17), the
//! client markers of `clear_activation_markers` (track numbers, dice decorations and pushback
//! squares are derived in the fast core, never stored). Move squares are stored
//! (`Position::move_squares`): `change_acting_player` clears them when the player changes, the
//! caller's `moves::update_move_squares` fills them.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::enums::{PlayerAction, SkillId, TurnMode};
use crate::props::{prop, skill_props, SKILLS_USAGE_REGULAR};
use crate::pstate::{BLOCKED, MOVING, PRONE, STANDING};
use crate::state::{ap, Position, SkillSet};

/// A rule path the fast core does not hold yet; the caller drops out of native play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unported(pub &'static str);

/// `PlayerAction::delegate`: a declared ALL_YOU_CAN_EAT is stored as THROW_BOMB.
#[inline]
pub fn delegate(a: PlayerAction) -> PlayerAction {
    if a == PlayerAction::AllYouCanEat {
        PlayerAction::ThrowBomb
    } else {
        a
    }
}

/// `ActingPlayer::acted` (Java `hasActed()`): moved, fouled, blocked, passed, triggered an
/// effect, used a skill, or forgone.
#[inline]
pub fn acted(pos: &Position) -> bool {
    pos.acting.flag(ap::ACTED) || !pos.acting.used_skills.is_empty()
}

/// bb2025 `GameMechanic::is_activation_without_declared_action` (SQUIG_RAGE switch on).
#[inline]
fn undeclared(a: Option<PlayerAction>) -> bool {
    a == Some(PlayerAction::SquigRage)
}

/// `ActingPlayer::set_standing_up`.
pub fn set_standing_up(pos: &mut Position, v: bool) {
    if v == pos.acting.flag(ap::STANDING_UP) {
        return;
    }
    if v {
        pos.acting.set_flag(ap::WAS_PRONE, true);
    }
    pos.acting.set_flag(ap::STANDING_UP, v);
}

/// `ActingPlayer::set_jumping`.
pub fn set_jumping(pos: &mut Position, v: bool) {
    if v == pos.acting.flag(ap::JUMPING) {
        return;
    }
    pos.acting.set_flag(ap::JUMPING, v);
    if !v {
        // set_jumps_without_modifiers(false)
        pos.acting.set_flag(ap::JUMPS_WITHOUT_MODIFIERS, false);
    }
}

/// `ActingPlayer::set_player`: the per-activation reset on a different player, then the action.
fn set_player(pos: &mut Position, slot: Slot, action: PlayerAction) {
    if pos.acting.slot != slot {
        // Everything `set_player` resets; `strength` and `action` are not among them.
        let strength = pos.acting.strength;
        pos.acting = crate::state::Acting::NONE;
        pos.acting.strength = strength;
        pos.acting.slot = slot;
    }
    pos.acting.action = Some(action);
}

/// `retire_old_acting_player`.
fn retire_old_acting_player(pos: &mut Position) -> Result<(), Unported> {
    let old = pos.acting.slot;
    if old == NO_SLOT {
        return Ok(());
    }
    let Some(state) = pos.board.state(old) else { return Ok(()) };
    if state.base() != MOVING {
        // squig_rage_deactivate_undeclared
        if acted(pos) && undeclared(pos.acting.action) {
            pos.board.set_state(old, state.change_active(false));
        }
        return Ok(());
    }
    let was_prone = pos.acting.old_state.is_some_and(|s| s.base() == PRONE);
    let is_bomb_action = matches!(pos.acting.action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb));
    let bombardier_spent = pos.players[old as usize].has_prop(prop::ENABLE_THROW_BOMB_ACTION)
        && any_skill(&pos.acting.used_skills, |s| skill_props(s).has(prop::ENABLE_THROW_BOMB_ACTION));
    let retire_inactive = acted(pos) && (!is_bomb_action || bombardier_spent);
    let new_state = if retire_inactive {
        // squig_rage_retired_base: PRONE when the player was only activated by the Squig Rage
        // roll while prone (SquigRageService::is_only_activated_while_prone, which needs the
        // roll record), else STANDING.
        if pos.players[old as usize].has_skill(SkillId::SquigRage) && pos.acting.flag(ap::STANDING_UP) {
            return Err(Unported("squig rage retire"));
        }
        state.change_base(STANDING).change_active(false)
    } else if pos.acting.flag(ap::STANDING_UP) || was_prone {
        state.change_base(PRONE)
    } else {
        state.change_base(STANDING)
    };
    pos.board.set_state(old, new_state);
    Ok(())
}

fn any_skill(set: &SkillSet, f: impl Fn(SkillId) -> bool) -> bool {
    SkillId::ALL.iter().any(|s| set.has(*s) && f(*s))
}

/// `cleanup_granted_skills_on_deselect`: the old acting player leaves without having acted.
/// The granted-skill ledger is not carried (a position with one is not entered), so only the
/// Wisdom enhancement of the old player himself can be met.
fn cleanup_granted_skills_on_deselect(pos: &Position) -> Result<(), Unported> {
    if acted(pos) || pos.acting.slot == NO_SLOT {
        return Ok(());
    }
    if pos.players[pos.acting.slot as usize].wisdom_granted {
        return Err(Unported("wisdom enhancement removal"));
    }
    Ok(())
}

/// `reset_blocked_and_moving_players`: BLOCKED goes STANDING; MOVING goes STANDING except for
/// the acting player and the thrower, and not during a pass block on a dump-off.
pub fn reset_blocked_and_moving_players(pos: &mut Position) {
    let dump_off_pass_block = pos.g.turn_mode == TurnMode::DumpOffPassBlock;
    for s in 0..SLOTS as Slot {
        let Some(ps) = pos.board.state(s) else { continue };
        let base = ps.base();
        let reset = base == BLOCKED
            || (base == MOVING && s != pos.acting.slot && s != pos.g.thrower && !dump_off_pass_block);
        if reset {
            pos.board.set_state(s, ps.change_base(STANDING));
        }
    }
}

/// `change_acting_player` for a player (`player_id` not empty).
pub fn change_acting_player(pos: &mut Position, slot: Slot, action: PlayerAction, jumping: bool) -> Result<(), Unported> {
    let action = delegate(action);
    let changed = pos.acting.slot != slot;
    let previous_action = pos.acting.action;
    if changed && pos.acting.slot != NO_SLOT {
        retire_old_acting_player(pos)?;
        cleanup_granted_skills_on_deselect(pos)?;
    }
    let pre_state = pos.board.state(slot);
    let was_prone = pre_state.is_some_and(|s| s.base() == PRONE);
    set_player(pos, slot, action);
    if changed {
        pos.acting.strength = pos.players[slot as usize].stats[crate::state::stat::ST] as i16;
        set_standing_up(pos, was_prone);
    }
    set_jumping(pos, jumping);
    if changed {
        if !undeclared(Some(action)) {
            if let Some(pre) = pos.board.state(slot) {
                pos.board.set_state(slot, pre.change_base(MOVING));
            }
        }
    } else if undeclared(previous_action) && !undeclared(Some(action)) {
        if let Some(current) = pos.board.state(slot) {
            if current.base() != MOVING {
                pos.board.set_state(slot, current.change_base(MOVING));
            }
        }
    } else if !undeclared(previous_action) && undeclared(Some(action)) {
        if let (Some(current), Some(old)) = (pos.board.state(slot), pos.acting.old_state) {
            if current.base() == MOVING {
                pos.board.set_state(slot, current.change_base(old.base()));
            }
        }
    }
    if pos.acting.old_state.is_none() {
        pos.acting.old_state = pre_state;
    }
    if changed {
        // `reset_used_skills_in(Regular)`, keeping I'll Be Back marked.
        let p = &mut pos.players[slot as usize];
        let keep = p.used.has(SkillId::IllBeBack);
        for w in 0..4 {
            p.used.0[w] &= !SKILLS_USAGE_REGULAR[w];
        }
        if keep {
            p.used.insert(SkillId::IllBeBack);
        }
        // `clear_activation_markers`: of the four, only the move squares are stored.
        pos.move_squares.clear();
        reset_blocked_and_moving_players(pos);
    }
    Ok(())
}
