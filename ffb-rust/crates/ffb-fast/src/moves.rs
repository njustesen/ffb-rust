//! Movement queries (F6.2): `ffb-model/src/util/util_player.rs` `find_tacklezones`,
//! `find_adjacent_players_with_tacklezones`, `is_next_move_possible`, `has_move_left`,
//! `is_next_move_going_for_it`.

//!
//! Move squares: `ffb-engine/src/util/util_server_player_move.rs` `update_move_squares` /
//! `add_move_square`, with the minimum rolls they store: the dodge preview of
//! `ffb-engine/src/util/dodge_modifier_selection_service.rs` (`minimum_roll_dodge_preview`,
//! `find_modifiers`, `eligible_diving_tacklers`) over `ffb-mechanics` `DodgeModifierFactory`, and
//! the rush minimum of `GoForItModifierFactory` (bb2025 collection, Drunkard).

use crate::acting::{acted, Unported};
use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::enums::{PlayerAction, SkillId, TurnMode, Weather};
use crate::geom::Coord;
use crate::props::{prop, Prop, SKILLS_USABLE_EVERY_TURN};
use crate::state::{ap, opt, stat, MoveSq, Position, SkillSet};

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

/// `UtilServerPlayerMove::trim_unsafe_move_stack` (TRIM_UNSAFE_MOVE_STACK on): the first square
/// must be next to `from`, else the path is emptied; every later square that would need a roll
/// (not adjacent, a dodge, a rush) is cut together with the rest. A jump's first square is
/// unported.
pub fn trim_unsafe_move_stack(pos: &Position, from: Coord, path: &crate::geom::Path, jumping: bool) -> Result<crate::geom::Path, Unported> {
    let slot = pos.acting.slot;
    if from == Coord::NONE || path.is_empty() || slot == NO_SLOT {
        return Ok(*path);
    }
    if jumping {
        return Err(Unported("jump path"));
    }
    let squares = path.as_slice();
    if from.distance_in_steps(squares[0]) != 1 {
        return Ok(crate::geom::Path::EMPTY);
    }
    let p = &pos.players[slot as usize];
    let ma = p.stats[stat::MA] as i16;
    let mut previous = squares[0];
    let mut simulated_current_move = pos.acting.current_move + 1;
    for (i, &c) in squares.iter().enumerate().skip(1) {
        // `step_requires_roll`
        let dodging = !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING)
            && adjacent_with_tacklezones(pos, !is_home_slot(slot), previous) > 0;
        // `simulated_go_for_it`
        let rush = if pos.g.turn_mode == TurnMode::KickoffReturn || is_pass_block(pos.g.turn_mode) {
            false
        } else if pos.acting.flag(ap::STANDING_UP) && !acted(pos) && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
            3 >= ma
        } else {
            simulated_current_move >= ma
        };
        if previous.distance_in_steps(c) != 1 || dodging || rush {
            return Ok(path.truncated(i));
        }
        simulated_current_move += 1;
        previous = c;
    }
    Ok(*path)
}

/// `PlayerAction::is_moving`.
pub fn is_moving(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Move
            | PlayerAction::BlitzMove
            | PlayerAction::HandOverMove
            | PlayerAction::PassMove
            | PlayerAction::FoulMove
            | PlayerAction::ThrowTeamMateMove
            | PlayerAction::KickTeamMateMove
            | PlayerAction::GazeMove
            | PlayerAction::PutridRegurgitationMove
            | PlayerAction::KickEmBlitz
            | PlayerAction::SecureTheBall
            | PlayerAction::PuntMove
    )
}

/// `SkillUsageType::is_usable_every_turn` of the skill.
#[inline]
fn every_turn(s: SkillId) -> bool {
    SkillSet(SKILLS_USABLE_EVERY_TURN).has(s)
}

/// Players of the home (or away) team with tackle zones next to `coord` that hold (`want`) or
/// lack (`!want`) the property.
fn adjacent_with_tacklezones_and(pos: &Position, home_team: bool, coord: Coord, p: Prop, want: bool) -> i16 {
    let mut n = 0;
    for c in coord.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT
            && is_home_slot(s) == home_team
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && pos.players[s as usize].has_prop(p) == want
        {
            n += 1;
        }
    }
    n
}

/// `UtilPlayer::find_eligible_diving_tacklers(game, from, to, leaving_tz_only)` is not empty:
/// an opponent with tackle zones next to `from` that can tackle a dodging player, is not the
/// thrower (nor, during a dump-off, the attacker or defender), is not pinned, and, under
/// `divingTackleLeavingTzOnly`, is not next to `to`.
pub fn has_eligible_diving_tackler(pos: &Position, from: Coord, to: Coord) -> bool {
    let a = pos.acting.slot;
    if a == NO_SLOT {
        return false;
    }
    let leaving_only = pos.g.options & opt::DIVING_TACKLE_LEAVING_TZ_ONLY != 0;
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || is_home_slot(s) == is_home_slot(a) {
            continue;
        }
        let Some(st) = pos.board.state(s) else { continue };
        if !st.has_tacklezones() || !pos.players[s as usize].has_prop(prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER) {
            continue;
        }
        if s == pos.g.thrower || (pos.g.turn_mode == TurnMode::DumpOff && s == pos.g.defender) {
            continue;
        }
        if st.is_pinned() || (leaving_only && c.is_adjacent(to)) {
            continue;
        }
        return true;
    }
    false
}

/// bb2025 `AgilityMechanic.minimumRollDodgePreview` for the acting player stepping `from` →
/// `to`: `max(2, AG + modifiers)`. The modifiers: one per opposing tackle zone on `to` (unless
/// the player ignores tackle zones when dodging); 1 when an opponent marking `from` makes
/// dodging harder (the engine adds the modifier value 1 whatever the count); the bonuses of
/// every-turn skills (Two Heads, Titchy, an unused Break Tackle by strength); 2 for a pending
/// Diving Tackle.
pub fn minimum_roll_dodge_preview(pos: &Position, from: Coord, to: Coord) -> u8 {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let opp_home = !is_home_slot(slot);
    let mut sum: i16 = 0;
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        sum += adjacent_with_tacklezones_and(pos, opp_home, to, prop::HAS_NO_TACKLEZONE_FOR_DODGING, false);
    }
    if adjacent_with_tacklezones_and(pos, opp_home, from, prop::MAKES_DODGING_HARDER, true) > 0 {
        sum += 1;
    }
    for s in [SkillId::TwoHeads, SkillId::Titchy] {
        if p.has_skill(s) && every_turn(s) {
            sum -= 1;
        }
    }
    let bt = SkillId::BreakTackle;
    if p.has_skill(bt) && every_turn(bt) && !pos.acting.used_skills.has(bt) && !p.used.has(bt) {
        sum -= match p.stats[stat::ST] {
            5.. => 3,
            4 => 2,
            _ => 1,
        };
    }
    if has_eligible_diving_tackler(pos, from, to) {
        sum += 2;
    }
    (p.stats[stat::AG] as i16 + sum).max(2) as u8
}

/// The rush minimum of the acting player: `max(2, 2 + modifiers)` with Blizzard, Moles under
/// the Pitch (the other team is listed) and Drunkard, 1 each. BB2025 has no cards.
pub fn minimum_roll_gfi(pos: &Position) -> u8 {
    let slot = pos.acting.slot;
    let mut total = 0;
    if pos.g.weather == Weather::Blizzard {
        total += 1;
    }
    if pos.g.moles[is_home_slot(slot) as usize] {
        total += 1;
    }
    if pos.players[slot as usize].has_skill(SkillId::Drunkard) {
        total += 1;
    }
    2 + total
}

/// `add_move_square(game, false, coordinate)`.
fn add_move_square(pos: &mut Position, from: Coord, to: Coord) {
    let slot = pos.acting.slot;
    let dodging = !pos.players[slot as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING) && find_tacklezones(pos, slot) > 0;
    let dodge = if dodging { minimum_roll_dodge_preview(pos, from, to) } else { 0 };
    let gfi = if is_next_move_going_for_it(pos) { minimum_roll_gfi(pos) } else { 0 };
    pos.move_squares.add(MoveSq { c: to, dodge, gfi });
}

/// `UtilServerPlayerMove::update_move_squares(game, jumping)`. Unported: jumping, and the pass
/// block turn modes.
pub fn update_move_squares(pos: &mut Position, jumping: bool) -> Result<(), Unported> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Ok(());
    }
    pos.move_squares.clear();
    let from = pos.board.coord(slot);
    if from == Coord::NONE {
        return Ok(());
    }
    if !pos.acting.action.is_some_and(is_moving) || !is_next_move_possible(pos, jumping) || !from.is_on_pitch() {
        return Ok(());
    }
    if pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
        // The engine adds the four orthogonal squares without looking at who stands there.
        if jumping {
            return Err(Unported("jump move squares"));
        }
        for to in [from.add(-1, 0), from.add(1, 0), from.add(0, -1), from.add(0, 1)] {
            if to.is_on_pitch() {
                add_move_square(pos, from, to);
            }
        }
        return Ok(());
    }
    if jumping {
        return Err(Unported("jump move squares"));
    }
    if is_pass_block(pos.g.turn_mode) {
        return Err(Unported("pass block move squares"));
    }
    for to in from.neighbours() {
        if !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
            continue;
        }
        if pos.g.turn_mode == TurnMode::KickoffReturn {
            // HALF_HOME is x 0..=12, HALF_AWAY x 13..=25.
            let in_own_half = if pos.g.home_playing { to.x <= 12 } else { to.x >= 13 };
            if !in_own_half {
                continue;
            }
        }
        add_move_square(pos, from, to);
    }
    Ok(())
}
