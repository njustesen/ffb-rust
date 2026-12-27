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

use crate::board::{Slot, NO_SLOT};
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
pub fn set_player(pos: &mut Position, slot: Slot, action: PlayerAction) {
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
        state.change_base(squig_rage_retired_base(pos, old)).change_active(false)
    } else if pos.acting.flag(ap::STANDING_UP) || was_prone {
        state.change_base(PRONE)
    } else {
        state.change_base(STANDING)
    };
    pos.board.set_state(old, new_state);
    Ok(())
}

/// `squig_rage_retired_base` (`ffb-engine/src/step/util_server_steps.rs`; bb2025
/// `remains_prone_when_deactivated` = `SquigRageService::is_only_activated_while_prone`): the
/// base a retired acting player `old` who has acted is left with. PRONE when he rolled for his
/// rage skill in this activation (`has_rolled`: the skill marked used by the acting player or
/// the player), stood up, and did nothing else that counts (`has_acted_ignoring_negative_traits`;
/// the rage skill is a negative trait); else STANDING.
pub fn squig_rage_retired_base(pos: &Position, old: Slot) -> u32 {
    match crate::reroll::only_skill_with(pos, old, prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        Some(Some(rage))
            if (pos.acting.used_skills.has(rage) || pos.used[old as usize].has(rage))
                && pos.acting.flag(ap::STANDING_UP)
                && !crate::reroll::has_acted_ignoring_negative_traits(pos) =>
        {
            PRONE
        }
        _ => STANDING,
    }
}

fn any_skill(set: &SkillSet, f: impl Fn(SkillId) -> bool) -> bool {
    SkillId::ALL.iter().any(|s| set.has(*s) && f(*s))
}

/// `cleanup_granted_skills_on_deselect`: the old acting player leaves without having acted. His
/// own Wisdom enhancement goes (`enhancements_to_remove_at_end_of_turn`, bb2025: the Wisdom
/// source), then the ledger (`skills_granted_by`, held as `Acting::wisdom_target`) is undone:
/// the granter, the acting player himself, gets his Wisdom of the White Dwarf unmarked, the
/// target loses the enhancement. The one Wisdom grant a position holds is its table's
/// (`Players::wisdom`). (m37, class a) Never `Err`: a table with the Wisdom grant always knows
/// the table without it (`players::derive` `Change::Wisdom` and a raise over it,
/// `TableX::build_wisdom`, the bridge's tables: every maker sets `base`), so the removal is
/// [`Players::unwisdom`](crate::players::Players::unwisdom) itself. The `Result` stays for the
/// callers.
pub(crate) fn cleanup_granted_skills_on_deselect(pos: &mut Position) -> Result<(), Unported> {
    let old = pos.acting.slot;
    if acted(pos) || old == NO_SLOT {
        return Ok(());
    }
    if pos.players.wisdom().is_some_and(|w| w.slot == old) {
        let removed = pos.players.unwisdom();
        debug_assert!(removed, "a Wisdom table that does not know the table without the grant");
    }
    let target = pos.acting.wisdom_target;
    if target != NO_SLOT {
        pos.used[old as usize].remove(SkillId::WisdomOfTheWhiteDwarf);
        if pos.players.wisdom().is_some_and(|w| w.slot == target) {
            let removed = pos.players.unwisdom();
            debug_assert!(removed, "a Wisdom table that does not know the table without the grant");
        }
    }
    Ok(())
}

/// `reset_blocked_and_moving_players`: BLOCKED goes STANDING; MOVING goes STANDING except for
/// the acting player and the thrower, and not during a pass block on a dump-off.
pub fn reset_blocked_and_moving_players(pos: &mut Position) {
    let dump_off_pass_block = pos.g.turn_mode == TurnMode::DumpOffPassBlock;
    // Only the BLOCKED and MOVING players can change, and a reset changes no other player's
    // state: they are found in one pass, then visited in slot order as the loop over every
    // slot did (`tests::reset_visits_the_players_the_full_loop_does`).
    // (The board keeps the set: `Board::blocked_or_moving`, held to the states by
    // `Board::check`.)
    let mut todo = pos.board.blocked_or_moving();
    debug_assert_eq!(todo, pos.board.slots_with_base(BLOCKED, MOVING));
    while todo != 0 {
        let s = todo.trailing_zeros() as Slot;
        todo &= todo - 1;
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
        let used = &mut pos.used[slot as usize];
        let keep = used.has(SkillId::IllBeBack);
        const REGULAR_USED: crate::state::UsedSet = crate::state::UsedSet::of_lossy(&crate::state::SkillSet(SKILLS_USAGE_REGULAR));
        used.remove_all(&REGULAR_USED);
        if keep {
            used.insert(SkillId::IllBeBack);
        }
        // `clear_activation_markers`: of the four, only the move squares are stored.
        pos.move_squares.clear();
        reset_blocked_and_moving_players(pos);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::SLOTS;
    use crate::geom::Coord;
    use crate::pstate::PState;

    /// `reset_blocked_and_moving_players` as it was written first: every slot in turn.
    fn reference(pos: &mut Position) {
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

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    /// On random boards (players with and without a state entry, on shared squares, in the
    /// boxes, every base, random flag bits, every turn mode, any acting player and thrower)
    /// the reset leaves the board the loop over every slot leaves.
    #[test]
    fn reset_visits_the_players_the_full_loop_does() {
        let mut r = Rng(0x2545_F491_4F6C_DD1D);
        let mut resets = 0;
        for i in 0..20_000 {
            let mut pos = Position::blank();
            for s in 0..SLOTS as Slot {
                match r.next() % 8 {
                    0 => continue,
                    1 => pos.board.set_coord(s, Coord::new(-1 - (r.next() % 3) as i8, (r.next() % 15) as i8)),
                    // A narrow strip, so players share squares.
                    _ => pos.board.set_coord(s, Coord::new((r.next() % 6) as i8, (r.next() % 5) as i8)),
                }
                if r.next() % 10 != 0 {
                    let base = match r.next() % 4 {
                        0 => BLOCKED,
                        1 => MOVING,
                        2 => STANDING,
                        _ => (r.next() % 0x14) as u32,
                    };
                    let flags = if r.next() % 2 == 0 { (r.next() as u32) & 0xffff_ff00 } else { 0 };
                    pos.board.set_state(s, PState(base | flags));
                }
            }
            pos.g.turn_mode = TurnMode::ALL[(r.next() % TurnMode::COUNT as u64) as usize];
            pos.acting.slot = if r.next() % 4 == 0 { NO_SLOT } else { (r.next() % SLOTS as u64) as Slot };
            pos.g.thrower = if r.next() % 2 == 0 { NO_SLOT } else { (r.next() % SLOTS as u64) as Slot };
            let (mut a, mut b) = (pos, pos);
            reset_blocked_and_moving_players(&mut a);
            reference(&mut b);
            for s in 0..SLOTS as Slot {
                assert_eq!(a.board.state(s), b.board.state(s), "position {i} slot {s}");
                assert_eq!(a.board.coord(s), b.board.coord(s), "position {i} slot {s}");
                resets += (b.board.state(s) != pos.board.state(s)) as u32;
            }
            assert_eq!(a.board.state_slots(), b.board.state_slots(), "position {i}");
            assert_eq!(a.board.occupied_squares(), b.board.occupied_squares(), "position {i}");
            for home in [true, false] {
                assert_eq!(a.board.tacklezone_squares(home), b.board.tacklezone_squares(home), "position {i}");
            }
            assert!(a.board.check().is_ok(), "position {i}");
        }
        assert!(resets > 100_000, "only {resets} resets");
    }

    /// `util_server_steps.rs` `squig_rage_retired_base` (and its tests'
    /// `an_undeclared_squig_rage_activation_is_used_up_on_deselect` set-up): a prone squig who
    /// rolled for his rage, declared a move and did nothing else is left PRONE when the next
    /// player is selected; one who moved, or who did not roll, STANDING; without the skill the
    /// rule is not asked.
    #[test]
    fn a_squig_only_activated_while_prone_stays_prone() {
        use crate::pstate::BIT_ACTIVE;
        let run = |rolled: bool, moved: bool, squig: bool| {
            let mut pos = Position::blank();
            if squig {
                let mut s = SkillSet::EMPTY;
                s.insert(SkillId::SquigRage);
                pos.players[1].set_skills(s);
            }
            pos.board.set_coord(1, Coord::new(5, 5));
            pos.board.set_state(1, PState(PRONE | BIT_ACTIVE));
            pos.board.set_coord(2, Coord::new(8, 8));
            pos.board.set_state(2, PState(STANDING | BIT_ACTIVE));
            assert!(change_acting_player(&mut pos, 1, PlayerAction::SquigRage, false).is_ok());
            assert_eq!(pos.board.state(1).map(|s| s.base()), Some(PRONE));
            if rolled {
                pos.acting.used_skills.insert(SkillId::SquigRage);
            }
            assert!(change_acting_player(&mut pos, 1, PlayerAction::Move, false).is_ok());
            assert_eq!(pos.board.state(1).map(|s| s.base()), Some(MOVING));
            if moved {
                pos.acting.set_flag(ap::HAS_MOVED, true);
            }
            // Something that counts as acted for the retirement, the rage roll or the move.
            if !rolled && !moved {
                pos.acting.used_skills.insert(SkillId::Dodge);
            }
            assert!(change_acting_player(&mut pos, 2, PlayerAction::Move, false).is_ok());
            let st = pos.board.state(1).unwrap();
            assert!(!st.is_active());
            st.base()
        };
        assert_eq!(run(true, false, true), PRONE);
        assert_eq!(run(true, true, true), STANDING);
        assert_eq!(run(false, false, true), STANDING);
        assert_eq!(run(true, false, false), STANDING);
    }
}
