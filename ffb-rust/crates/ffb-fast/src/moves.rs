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
    // The board keeps the squares whose `player_at` is of a team with tackle zones
    // (`Board::tacklezone_squares`, held to the slots by `Board::check`): the count is the
    // members next to the square. Off the pitch (a box square next to the pitch's border
    // column) the walk below answers.
    if coord.is_on_pitch() {
        let n = crate::board::Board::count_next_to(pos.board.tacklezone_squares(home_team), coord);
        debug_assert_eq!(n, adjacent_with_tacklezones_walk(pos, home_team, coord));
        return n;
    }
    adjacent_with_tacklezones_walk(pos, home_team, coord)
}

/// [`adjacent_with_tacklezones`] by a walk over the eight squares.
pub fn adjacent_with_tacklezones_walk(pos: &Position, home_team: bool, coord: Coord) -> u8 {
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
                if p.has_unused_prop(&pos.used[a.slot as usize], prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
                    extra_move += 1;
                }
                if jumping {
                    extra_move -= 1;
                }
            }
            a.current_move < pos.ma(a.slot) as i16 + extra_move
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
    let ma = pos.ma(a.slot) as i16;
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
/// (not adjacent, a dodge, a rush) is cut together with the rest. With `jumping` the first
/// square must be a valid jump instead, and the simulated move starts two further. (`Result`
/// is kept for the callers: nothing is unported.)
pub fn trim_unsafe_move_stack(pos: &Position, from: Coord, path: &crate::geom::Path, jumping: bool) -> Result<crate::geom::Path, Unported> {
    let slot = pos.acting.slot;
    if from == Coord::NONE || path.is_empty() || slot == NO_SLOT {
        return Ok(*path);
    }
    let squares = path.as_slice();
    // A jump's first square must be a valid jump.
    let first_ok = if jumping { is_valid_jump(pos, slot, from, squares[0]) } else { from.distance_in_steps(squares[0]) == 1 };
    if !first_ok {
        return Ok(crate::geom::Path::EMPTY);
    }
    let p = &pos.players[slot as usize];
    let ma = pos.ma(slot) as i16;
    let mut previous = squares[0];
    let mut simulated_current_move = pos.acting.current_move + if jumping { 2 } else { 1 };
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
pub(crate) fn adjacent_with_tacklezones_and(pos: &Position, home_team: bool, coord: Coord, p: Prop, want: bool) -> i16 {
    // No player of the team with tackle zones next to the square: none with the property.
    if coord.is_on_pitch() && crate::board::Board::next_to(pos.board.tacklezone_squares(home_team), coord) == [0; 3] {
        return 0;
    }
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
    has_eligible_tackler(pos, from, to, prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER)
}

/// [`has_eligible_diving_tackler`] with the tackler's property `tackle` (the dodge's, or
/// `find_eligible_jump_tacklers`' CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER).
fn has_eligible_tackler(pos: &Position, from: Coord, to: Coord, tackle: Prop) -> bool {
    let a = pos.acting.slot;
    if a == NO_SLOT {
        return false;
    }
    let leaving_only = pos.g.options & opt::DIVING_TACKLE_LEAVING_TZ_ONLY != 0;
    // Every tackler is an opponent with tackle zones next to `from`.
    if from.is_on_pitch() && crate::board::Board::next_to(pos.board.tacklezone_squares(!is_home_slot(a)), from) == [0; 3] {
        return false;
    }
    for c in from.neighbours() {
        if c.is_on_pitch() && is_eligible_tackler(pos, a, c, to, leaving_only, tackle) {
            return true;
        }
    }
    false
}

/// Whether the player on `c` (a square next to the square left) is one of
/// `find_eligible_diving_tacklers` for the mover `a`: see [`has_eligible_diving_tackler`].
fn is_eligible_tackler(pos: &Position, a: Slot, c: Coord, to: Coord, leaving_only: bool, tackle: Prop) -> bool {
    let s = pos.board.player_at(c);
    if s == NO_SLOT || is_home_slot(s) == is_home_slot(a) {
        return false;
    }
    let Some(st) = pos.board.state(s) else { return false };
    if !st.has_tacklezones() || !pos.players[s as usize].has_prop(tackle) {
        return false;
    }
    if s == pos.g.thrower || (pos.g.turn_mode == TurnMode::DumpOff && s == pos.g.defender) {
        return false;
    }
    !(st.is_pinned() || (leaving_only && c.is_adjacent(to)))
}

/// The players of `find_eligible_diving_tacklers(game, from, to, ..)` as a set of slots: the
/// players the Diving Tackle PlayerChoice offers (read by the legal list).
pub fn eligible_diving_tacklers(pos: &Position, from: Coord, to: Coord) -> u64 {
    let a = pos.acting.slot;
    let mut set = 0u64;
    if a == NO_SLOT {
        return set;
    }
    let leaving_only = pos.g.options & opt::DIVING_TACKLE_LEAVING_TZ_ONLY != 0;
    for c in from.neighbours() {
        if c.is_on_pitch() && is_eligible_tackler(pos, a, c, to, leaving_only, prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER) {
            set |= 1 << pos.board.player_at(c);
        }
    }
    set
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
    if p.has_skill(bt) && every_turn(bt) && !pos.acting.used_skills.has(bt) && !pos.used[slot as usize].has(bt) {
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

/// [`minimum_roll_dodge_preview`] for many squares `to` next to one pitch square `from`: what
/// does not depend on `to` is read once (`tests::the_dodge_preview_from_a_square_is_the_preview`
/// holds the two to each other).
#[derive(Clone, Copy)]
pub struct DodgeFrom {
    /// The dodger's agility with every modifier but the tackle zones on `to` and Diving Tackle.
    base: i16,
    /// The tackle zones on `to` count (the dodger does not ignore them when dodging).
    zones: bool,
    opp_home: bool,
    /// Bit `k`: on the `k`-th square of `from.neighbours()` stands a Diving Tackle player who
    /// is eligible but for the test on `to` (`divingTackleLeavingTzOnly`).
    tacklers: u8,
    leaving_only: bool,
    from: Coord,
}

impl DodgeFrom {
    /// For the acting player (there is one) on the pitch square `from`.
    pub fn of(pos: &Position, from: Coord) -> DodgeFrom {
        let slot = pos.acting.slot;
        let p = &pos.players[slot as usize];
        let opp_home = !is_home_slot(slot);
        let mut base = p.stats[stat::AG] as i16;
        if adjacent_with_tacklezones_and(pos, opp_home, from, prop::MAKES_DODGING_HARDER, true) > 0 {
            base += 1;
        }
        for s in [SkillId::TwoHeads, SkillId::Titchy] {
            if p.has_skill(s) && every_turn(s) {
                base -= 1;
            }
        }
        let bt = SkillId::BreakTackle;
        if p.has_skill(bt) && every_turn(bt) && !pos.acting.used_skills.has(bt) && !pos.used[slot as usize].has(bt) {
            base -= match p.stats[stat::ST] {
                5.. => 3,
                4 => 2,
                _ => 1,
            };
        }
        // `has_eligible_diving_tackler` without its test on `to`.
        let mut tacklers = 0u8;
        if crate::board::Board::next_to(pos.board.tacklezone_squares(opp_home), from) != [0; 3] {
            for (k, c) in from.neighbours().into_iter().enumerate() {
                if !c.is_on_pitch() {
                    continue;
                }
                let s = pos.board.player_at(c);
                if s == NO_SLOT || is_home_slot(s) != opp_home {
                    continue;
                }
                let Some(st) = pos.board.state(s) else { continue };
                if !st.has_tacklezones() || !pos.players[s as usize].has_prop(prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER) {
                    continue;
                }
                if s == pos.g.thrower || (pos.g.turn_mode == TurnMode::DumpOff && s == pos.g.defender) {
                    continue;
                }
                if st.is_pinned() {
                    continue;
                }
                tacklers |= 1 << k;
            }
        }
        DodgeFrom {
            base,
            zones: !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING),
            opp_home,
            tacklers,
            leaving_only: pos.g.options & opt::DIVING_TACKLE_LEAVING_TZ_ONLY != 0,
            from,
        }
    }

    /// `minimum_roll_dodge_preview(pos, from, to)` for a pitch square `to`.
    #[inline]
    pub fn minimum(&self, pos: &Position, to: Coord) -> u8 {
        let mut sum = self.base;
        if self.zones {
            // The opponents with tackle zones next to `to`, off the board's set (a square is
            // in it exactly when its `player_at` is such a player), less those without a
            // tackle zone for dodging.
            let near = crate::board::Board::next_to(pos.board.tacklezone_squares(self.opp_home), to);
            let mut i = 0;
            while i < 3 {
                let mut rows = near[i];
                while rows != 0 {
                    let y = rows.trailing_zeros() as i8;
                    rows &= rows - 1;
                    let s = pos.board.player_at(Coord::new(to.x - 1 + i as i8, y));
                    if s != NO_SLOT && !pos.players[s as usize].has_prop(prop::HAS_NO_TACKLEZONE_FOR_DODGING) {
                        sum += 1;
                    }
                }
                i += 1;
            }
        }
        if self.tacklers != 0 {
            let mut dives = !self.leaving_only;
            let mut left = self.tacklers;
            while !dives && left != 0 {
                let k = left.trailing_zeros() as usize;
                left &= left - 1;
                dives = !self.from.add(NEIGHBOUR_DX[k], NEIGHBOUR_DY[k]).is_adjacent(to);
            }
            if dives {
                sum += 2;
            }
        }
        sum.max(2) as u8
    }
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

/// (F17.1) The modifiers of [`minimum_roll_gfi`] as `report::gfi_mod` bits (the report's list).
pub fn gfi_modifier_bits(pos: &Position) -> u64 {
    use crate::report::gfi_mod;
    let slot = pos.acting.slot;
    let mut bits = 0;
    if pos.g.weather == Weather::Blizzard {
        bits |= gfi_mod::BLIZZARD;
    }
    if pos.g.moles[is_home_slot(slot) as usize] {
        bits |= gfi_mod::MOLES;
    }
    if pos.players[slot as usize].has_skill(SkillId::Drunkard) {
        bits |= gfi_mod::DRUNKARD;
    }
    bits
}

/// What `add_move_square(game, false, coordinate)` computes that does not depend on the
/// square: whether the step is a dodge (the acting player stands in a tackle zone and does
/// not ignore it), and the minimum rush roll (0 = no rush). Nothing they read changes while
/// the squares of one `update_move_squares` are added, so they are computed once a call.
#[derive(Clone, Copy)]
struct StepRolls {
    dodging: bool,
    gfi: u8,
}

fn step_rolls(pos: &Position) -> StepRolls {
    let slot = pos.acting.slot;
    let dodging = !pos.players[slot as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING) && find_tacklezones(pos, slot) > 0;
    let gfi = if is_next_move_going_for_it(pos) { minimum_roll_gfi(pos) } else { 0 };
    StepRolls { dodging, gfi }
}

/// `add_move_square(game, false, coordinate)` for a square that is not in the list yet.
#[inline]
fn add_move_square(pos: &mut Position, rolls: &mut Option<StepRolls>, from: Coord, to: Coord) {
    let r = match *rolls {
        Some(r) => r,
        None => {
            let r = step_rolls(pos);
            *rolls = Some(r);
            r
        }
    };
    let dodge = if r.dodging { minimum_roll_dodge_preview(pos, from, to) } else { 0 };
    pos.move_squares.push(MoveSq { c: to, dodge, gfi: r.gfi });
}

/// The steps of `Coord::neighbours`, in its order (north, then clockwise).
const NEIGHBOUR_DX: [i8; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const NEIGHBOUR_DY: [i8; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];

/// Bit `k`: the `k`-th square of `c.neighbours()` is on the pitch and not in `occupied`. For a
/// pitch square `c`.
#[inline]
fn free_neighbours(occupied: &crate::board::Columns, c: Coord) -> u8 {
    use crate::board::{COLS, ROWS_MASK};
    let (x, y) = (c.x as usize, c.y as u32);
    // The free rows y - 1, y, y + 1 of a column as bits 0, 1, 2 (a row off the pitch is not
    // free: bit 0 of the shifted word and bit 15 of the column are clear).
    let rows = |x: usize| (((!occupied[x] & ROWS_MASK) as u32) << 1 >> y) & 7;
    let mid = rows(x);
    let left = if x > 0 { rows(x - 1) } else { 0 };
    let right = if x + 1 < COLS { rows(x + 1) } else { 0 };
    // N, NE, E, SE, S, SW, W, NW.
    ((mid & 1)
        | (right & 1) << 1
        | (right >> 1 & 1) << 2
        | (right >> 2 & 1) << 3
        | (mid >> 2 & 1) << 4
        | (left >> 2 & 1) << 5
        | (left >> 1 & 1) << 6
        | (left & 1) << 7) as u8
}

/// [`free_neighbours`] by the walk `update_move_squares` made first: every neighbour that is
/// on the pitch and where `player_at` answers nobody.
#[allow(dead_code)]
fn free_neighbours_walk(pos: &Position, c: Coord) -> u8 {
    let mut free = 0;
    for (k, to) in c.neighbours().into_iter().enumerate() {
        if to.is_on_pitch() && pos.board.player_at(to) == NO_SLOT {
            free |= 1 << k;
        }
    }
    free
}

/// What `update_move_squares` does after it cleared the squares.
enum Plan {
    /// Nothing: no square to stand on, no moving action, no move left, off the pitch.
    Nothing,
    /// The four orthogonal squares of a player that moves randomly.
    Random(Coord),
    /// The free neighbouring squares.
    Neighbours(Coord),
    /// The free squares two steps away that are a valid jump.
    Jump(Coord),
}

/// The branch `update_move_squares(pos, jumping)` takes for an acting player, in the engine's
/// order of checks; `Err` where it is unported (the pass block turn modes).
fn plan(pos: &Position, slot: Slot, jumping: bool) -> Result<Plan, Unported> {
    let from = pos.board.coord(slot);
    if from == Coord::NONE {
        return Ok(Plan::Nothing);
    }
    if !pos.acting.action.is_some_and(is_moving) || !is_next_move_possible(pos, jumping) || !from.is_on_pitch() {
        return Ok(Plan::Nothing);
    }
    if pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
        // The four orthogonal squares are one step away: no valid jump among them.
        if jumping {
            return Ok(Plan::Nothing);
        }
        return Ok(Plan::Random(from));
    }
    // (The pass block turn modes keep a square only when `valid_pass_block_move`: the mixed On
    // the Ball mechanic's `distance + current_move <= 3`, see `pass_block_move`.)
    if jumping {
        return Ok(Plan::Jump(from));
    }
    Ok(Plan::Neighbours(from))
}

/// The pass block filter of `update_move_squares` (`TurnMode::is_pass_block`): the mixed
/// `OnTheBallMechanic::valid_pass_block_move`, `distance + current_move <= 3`. (Outside the pass
/// block modes every square passes.)
#[inline]
fn pass_block_move(pos: &Position, from: Coord, to: Coord) -> bool {
    !is_pass_block(pos.g.turn_mode) || from.distance_in_steps(to) + pos.acting.current_move as i32 <= 3
}

/// Whether `update_move_squares(pos, jumping)` would report itself unported, without doing
/// its work. For a caller whose next `update_move_squares` (same acting player) overwrites
/// what this one would have written: the squares are cleared and filled again by that call,
/// so only the unported answer of this one can be seen.
pub fn move_squares_unported(pos: &Position, jumping: bool) -> Result<(), Unported> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Ok(());
    }
    plan(pos, slot, jumping).map(|_| ())
}

/// `UtilServerPlayerMove::update_move_squares(game, jumping)`. (`Result` is kept for the
/// callers: nothing is unported.)
#[inline]
pub fn update_move_squares(pos: &mut Position, jumping: bool) -> Result<(), Unported> {
    crate::counters::add(crate::counters::MOVE_SQUARES, 1);
    let t0 = crate::counters::now();
    let r = move_squares_update(pos, jumping);
    crate::counters::lap(crate::counters::NS_MOVE_SQUARES, t0);
    r
}

/// What `update_move_squares(pos, false)` does for an acting player on the pitch square `from`
/// when its plan is the free neighbouring squares outside a kick-off return: a moving action,
/// a next move possible, a player that does not move randomly, no pass block turn mode, no
/// kick-off return. For a caller that knows all of that (`fastpath.rs`, which a build with
/// debug assertions holds to `update_move_squares`); everyone else calls `update_move_squares`.
#[inline]
pub fn neighbour_squares(pos: &mut Position, from: Coord) {
    // The free squares next to `from` (on the pitch: `plan`), off the occupancy set
    // (`Board::occupied_squares`: a pitch square is in it exactly when `player_at`
    // answers a player), in the order of `Coord::neighbours`. The loop below is the
    // reference (`tests::the_free_neighbours_are_the_walks`).
    let mut free = free_neighbours(pos.board.occupied_squares(), from);
    debug_assert_eq!(free, free_neighbours_walk(pos, from));
    if free == 0 {
        pos.move_squares.clear();
        return;
    }
    // What every square of this call shares (`add_move_square` asks it at the first square;
    // it reads no move square). Without a dodge a square is its coordinate and the rush
    // roll; with one it also holds its dodge roll, and what that roll shares between the
    // squares is read once ([`DodgeFrom`]). The list is written in one piece.
    let r = step_rolls(pos);
    let mut squares = [MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 }; 8];
    let mut n = 0;
    if r.dodging {
        let dodge = DodgeFrom::of(pos, from);
        while free != 0 {
            let k = free.trailing_zeros() as usize;
            free &= free - 1;
            let to = from.add(NEIGHBOUR_DX[k], NEIGHBOUR_DY[k]);
            debug_assert_eq!(dodge.minimum(pos, to), minimum_roll_dodge_preview(pos, from, to));
            squares[n] = MoveSq { c: to, dodge: dodge.minimum(pos, to), gfi: r.gfi };
            n += 1;
        }
    } else {
        while free != 0 {
            let k = free.trailing_zeros() as usize;
            free &= free - 1;
            squares[n] = MoveSq { c: from.add(NEIGHBOUR_DX[k], NEIGHBOUR_DY[k]), dodge: 0, gfi: r.gfi };
            n += 1;
        }
    }
    pos.move_squares.replace(&squares[..n]);
}

/// The jump branch of `update_move_squares(game, true)` for an acting player on the pitch
/// square `from` (the list is cleared): the squares `dx, dy` in -2..=2 (dx outer), free, on
/// the pitch (in a kick-off return in the own half), that are a valid jump; each with the jump
/// minimum (`add_move_square`: `max(2, AG)` for a jump without modifiers, else the undeclared
/// preview) and the rush minimum when the two squares go past the movement.
fn jump_squares(pos: &mut Position, from: Coord) {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let ma = pos.ma(slot) as i16;
    let gfi = if pos.acting.flag(ap::STANDING_UP) && !acted(pos) && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
        3 + 2 > ma
    } else {
        pos.acting.current_move + 2 > ma
    };
    let gfi = if gfi { minimum_roll_gfi(pos) } else { 0 };
    let without_modifiers = pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS);
    let ag = p.stats[stat::AG] as i16;
    for dx in -2i8..=2 {
        for dy in -2i8..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let to = from.add(dx, dy);
            if !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
                continue;
            }
            if pos.g.turn_mode == TurnMode::KickoffReturn {
                let in_own_half = if pos.g.home_playing { to.x <= 12 } else { to.x >= 13 };
                if !in_own_half {
                    continue;
                }
            }
            if !pass_block_move(pos, from, to) || !is_valid_jump(pos, slot, from, to) {
                continue;
            }
            let dodge = if without_modifiers { ag.max(2) as u8 } else { minimum_roll_jump_preview(pos, from, to) };
            pos.move_squares.push(MoveSq { c: to, dodge, gfi });
        }
    }
}

/// bb2025 `JumpMechanic::is_valid_jump`: two steps, and the player can leap or a prone or
/// stunned player lies on a square of the path (`PathFinderExtension::find_possible_path_squares`).
pub fn is_valid_jump(pos: &Position, slot: Slot, from: Coord, to: Coord) -> bool {
    if from == to || from.distance_in_steps(to) != 2 {
        return false;
    }
    if pos.players[slot as usize].has_prop(prop::CAN_LEAP) {
        return true;
    }
    // `dimension_variance`: a difference of 2 passes its half, of 1 itself or 0, of 0 0.
    let variance = |d: i8| -> ([i8; 2], usize) {
        match d.abs() {
            2 => ([d / 2, 0], 1),
            1 => ([d, 0], 2),
            _ => ([0, 0], 1),
        }
    };
    let (xs, nx) = variance(to.x - from.x);
    let (ys, ny) = variance(to.y - from.y);
    for &x in &xs[..nx] {
        for &y in &ys[..ny] {
            let c = from.add(x, y);
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s != NO_SLOT && pos.board.state(s).is_some_and(|st| st.is_prone_or_stunned()) {
                return true;
            }
        }
    }
    false
}

/// bb2025 `JumpMechanic::can_still_jump`: the player can leap or a prone or stunned player lies
/// next to him, and he does not move randomly.
pub fn can_still_jump(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return false;
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::MOVES_RANDOMLY) {
        return false;
    }
    if p.has_prop(prop::CAN_LEAP) {
        return true;
    }
    let at = pos.board.coord(slot);
    at != Coord::NONE
        && at.neighbours().iter().any(|&c| {
            c.is_on_pitch() && {
                let s = pos.board.player_at(c);
                s != NO_SLOT && pos.board.state(s).is_some_and(|st| st.is_prone_or_stunned())
            }
        })
}

/// `DivingTackleModifierService.jumpModifiers` is not empty: the jumper does not cancel the
/// tackle of a jumping player and `find_eligible_jump_tacklers(from, to)` names somebody.
pub fn jump_tackle_pending(pos: &Position, from: Coord, to: Coord) -> bool {
    let slot = pos.acting.slot;
    !pos.players[slot as usize].has_prop(prop::CANCELS_CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER)
        && has_eligible_tackler(pos, from, to, prop::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER)
}

/// The jump modifiers of `find_declared` for the acting player (bb2025 `JumpModifierFactory`):
/// the tackle zones (`max(from, to)`, unless Pogo applies), Prehensile Tail (+1, unless
/// cancelled), Very Long Legs (-1, applies unless the free modifiers are optional and it is not
/// selected), Consummate Professional (-1 when `cp`), and Leap (-1) when the sum with `prior`
/// (and the count with `prior_count`) calls for it. `pogo`: Pogo's tackle zone immunity applies.
pub fn jump_modifier_sum(pos: &Position, from: Coord, to: Coord, pogo: bool, vll: bool, cp: bool, leap: bool, prior: i16, prior_count: i16) -> i16 {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let opp_home = !is_home_slot(slot);
    let mut sum = 0i16;
    let mut count = prior_count;
    if !pogo {
        let n = adjacent_with_tacklezones(pos, opp_home, from).max(adjacent_with_tacklezones(pos, opp_home, to)) as i16;
        if n > 0 {
            sum += n;
            count += 1;
        }
    }
    if !p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER)
        && adjacent_with_tacklezones_and(pos, opp_home, from, prop::MAKES_JUMPING_HARDER, true) > 0
    {
        sum += 1;
        count += 1;
    }
    if vll {
        sum -= 1;
        count += 1;
    }
    if cp {
        sum -= 1;
        count += 1;
    }
    let acc = prior + sum;
    if leap && (acc > 1 || (acc > 0 && count > 1)) {
        sum -= 1;
    }
    sum
}

/// `minimum_roll_jump(find_undeclared(from, to))`, the move square preview of a jump: every
/// unused every-turn optional modifier selected (Very Long Legs; Consummate Professional is
/// once a game), the free modifiers not optional, and a Diving Tackle an opponent could still
/// declare (+2, counted before Leap).
pub fn minimum_roll_jump_preview(pos: &Position, from: Coord, to: Coord) -> u8 {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let dt = jump_tackle_pending(pos, from, to);
    let prior = if dt { 2 } else { 0 };
    let sum = jump_modifier_sum(
        pos,
        from,
        to,
        p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_JUMPING),
        p.has_skill(SkillId::VeryLongLegs),
        false,
        p.has_skill(SkillId::Leap),
        prior,
        dt as i16,
    ) + prior;
    (p.stats[stat::AG] as i16 + sum).max(2) as u8
}

fn move_squares_update(pos: &mut Position, jumping: bool) -> Result<(), Unported> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Ok(());
    }
    // (The engine clears the squares before it looks at anything: an unported answer leaves
    // them cleared too.)
    let plan = match plan(pos, slot, jumping) {
        Ok(plan) => plan,
        Err(e) => {
            pos.move_squares.clear();
            return Err(e);
        }
    };
    // The plain case writes the whole list itself (`MoveSquares::replace` clears what is left).
    let plain = pos.g.turn_mode != TurnMode::KickoffReturn && !is_pass_block(pos.g.turn_mode);
    if !matches!(plan, Plan::Neighbours(_)) || !plain {
        pos.move_squares.clear();
    }
    let mut rolls = None;
    match plan {
        Plan::Nothing => {}
        Plan::Random(from) => {
            // The engine adds the four orthogonal squares without looking at who stands there.
            // (Four different squares into the cleared list: none is in it already.)
            for to in [from.add(-1, 0), from.add(1, 0), from.add(0, -1), from.add(0, 1)] {
                if to.is_on_pitch() {
                    add_move_square(pos, &mut rolls, from, to);
                }
            }
        }
        Plan::Jump(from) => jump_squares(pos, from),
        Plan::Neighbours(from) if plain => neighbour_squares(pos, from),
        Plan::Neighbours(from) => {
            // Eight different squares into the cleared list.
            for to in from.neighbours() {
                if !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT || !pass_block_move(pos, from, to) {
                    continue;
                }
                if pos.g.turn_mode == TurnMode::KickoffReturn {
                    // HALF_HOME is x 0..=12, HALF_AWAY x 13..=25.
                    let in_own_half = if pos.g.home_playing { to.x <= 12 } else { to.x >= 13 };
                    if !in_own_half {
                        continue;
                    }
                }
                add_move_square(pos, &mut rolls, from, to);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::props::PropSet;
    use crate::pstate::PState;
    use crate::state::PlayerData;

    /// `update_move_squares` as it was written first: everything per square, the list searched
    /// on every add. The reference of the test below.
    fn reference(pos: &mut Position, jumping: bool) -> Result<(), Unported> {
        fn add(pos: &mut Position, from: Coord, to: Coord) {
            let slot = pos.acting.slot;
            let dodging =
                !pos.players[slot as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING) && find_tacklezones(pos, slot) > 0;
            let dodge = if dodging { minimum_roll_dodge_preview(pos, from, to) } else { 0 };
            let gfi = if is_next_move_going_for_it(pos) { minimum_roll_gfi(pos) } else { 0 };
            pos.move_squares.add(MoveSq { c: to, dodge, gfi });
        }
        let slot = pos.acting.slot;
        if slot == NO_SLOT {
            return Ok(());
        }
        pos.move_squares = crate::state::MoveSquares::EMPTY;
        let from = pos.board.coord(slot);
        if from == Coord::NONE {
            return Ok(());
        }
        if !pos.acting.action.is_some_and(is_moving) || !is_next_move_possible(pos, jumping) || !from.is_on_pitch() {
            return Ok(());
        }
        if pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
            for to in [from.add(-1, 0), from.add(1, 0), from.add(0, -1), from.add(0, 1)] {
                if to.is_on_pitch() && (!jumping || is_valid_jump(pos, slot, from, to)) {
                    add(pos, from, to);
                }
            }
            return Ok(());
        }
        if jumping {
            for dx in -2i8..=2 {
                for dy in -2i8..=2 {
                    let to = from.add(dx, dy);
                    if (dx, dy) == (0, 0) || !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
                        continue;
                    }
                    if pos.g.turn_mode == TurnMode::KickoffReturn && (to.x <= 12) != pos.g.home_playing {
                        continue;
                    }
                    // `valid_pass_block_move`.
                    if is_pass_block(pos.g.turn_mode) && from.distance_in_steps(to) + pos.acting.current_move as i32 > 3 {
                        continue;
                    }
                    if !is_valid_jump(pos, slot, from, to) {
                        continue;
                    }
                    let p = &pos.players[slot as usize];
                    let dodge = if pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS) {
                        (p.stats[stat::AG] as i16).max(2) as u8
                    } else {
                        minimum_roll_jump_preview(pos, from, to)
                    };
                    let ma = pos.ma(slot) as i16;
                    let rush = if pos.acting.flag(ap::STANDING_UP) && !acted(pos) && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
                        3 + from.distance_in_steps(to) as i16 > ma
                    } else {
                        pos.acting.current_move + from.distance_in_steps(to) as i16 > ma
                    };
                    let gfi = if rush { minimum_roll_gfi(pos) } else { 0 };
                    pos.move_squares.add(MoveSq { c: to, dodge, gfi });
                }
            }
            return Ok(());
        }
        for to in from.neighbours() {
            if !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
                continue;
            }
            if pos.g.turn_mode == TurnMode::KickoffReturn {
                let in_own_half = if pos.g.home_playing { to.x <= 12 } else { to.x >= 13 };
                if !in_own_half {
                    continue;
                }
            }
            if is_pass_block(pos.g.turn_mode) && 1 + pos.acting.current_move as i32 > 3 {
                continue;
            }
            add(pos, from, to);
        }
        Ok(())
    }

    pub(crate) struct Rng(pub(crate) u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        pub(crate) fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// A crowded random position around an acting player: players of both teams with random
    /// states and skills on a small patch (borders included), random acting-player flags, move
    /// spent, action, turn mode, weather, moles, options.
    pub(crate) fn random_position(r: &mut Rng) -> Position {
        let mut pos = Position::blank();
        let (x0, y0) = match r.below(4) {
            0 => (0, 0),
            1 => (21, 10),
            2 => (10, 5),
            _ => (r.below(22) as i8, r.below(11) as i8),
        };
        for slot in 0..crate::board::SLOTS as Slot {
            if r.below(3) == 0 {
                continue;
            }
            let c = if r.below(12) == 0 { Coord::new(crate::geom::RSV_HOME_X, r.below(10) as i8) } else { Coord::new(x0 + r.below(5) as i8, y0 + r.below(5) as i8) };
            pos.board.set_coord(slot, c);
            // Any base state, with and without the active bit.
            let base = r.below(20) as u32;
            pos.board.set_state(slot, PState(base | if r.below(2) == 0 { crate::pstate::BIT_ACTIVE } else { 0 }));
            let mut skills = SkillSet::EMPTY;
            for _ in 0..r.below(4) {
                skills.insert(SkillId::ALL[r.below(SkillId::COUNT as u64) as usize]);
            }
            for s in [SkillId::TwoHeads, SkillId::Titchy, SkillId::BreakTackle, SkillId::Drunkard, SkillId::DivingTackle, SkillId::PrehensileTail, SkillId::BallAndChain] {
                if r.below(8) == 0 {
                    skills.insert(s);
                }
            }
            let mut used = crate::state::UsedSet::EMPTY;
            if r.below(4) == 0 {
                used.insert(SkillId::BreakTackle);
            }
            let stats = [r.below(10) as i8, 1 + r.below(6) as i8, 1 + r.below(6) as i8, r.below(7) as i8, 3 + r.below(9) as i8];
            pos.players[slot as usize] = PlayerData::new(stats, skills, PropSet::EMPTY);
            pos.used[slot as usize] = used;
        }
        pos.acting.slot = if r.below(30) == 0 { NO_SLOT } else { r.below(crate::board::SLOTS as u64) as Slot };
        pos.acting.action = match r.below(6) {
            0 => None,
            1 => Some(PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize]),
            2 => Some(PlayerAction::BlitzMove),
            _ => Some(PlayerAction::Move),
        };
        pos.acting.current_move = r.below(12) as i16;
        pos.acting.flags = 0;
        for bit in [ap::GOES_FOR_IT, ap::STANDING_UP, ap::JUMPING, ap::HELD_IN_PLACE, ap::HAS_MOVED, ap::HAS_BLOCKED] {
            if r.below(5) == 0 {
                pos.acting.flags |= bit;
            }
        }
        if r.below(4) == 0 {
            pos.acting.used_skills.insert(SkillId::BreakTackle);
        }
        pos.g.turn_mode = match r.below(8) {
            0 => TurnMode::KickoffReturn,
            1 => TurnMode::PassBlock,
            2 => TurnMode::DumpOff,
            3 => TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize],
            _ => TurnMode::Regular,
        };
        pos.g.home_playing = r.below(2) == 0;
        pos.g.weather = if r.below(3) == 0 { Weather::Blizzard } else { Weather::Nice };
        pos.g.moles = [r.below(4) == 0, r.below(4) == 0];
        pos.g.options = if r.below(2) == 0 { opt::DIVING_TACKLE_LEAVING_TZ_ONLY } else { 0 };
        pos.g.thrower = if r.below(4) == 0 { r.below(crate::board::SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.defender = if r.below(4) == 0 { r.below(crate::board::SLOTS as u64) as Slot } else { NO_SLOT };
        // What was there before: sometimes squares of an earlier update.
        for _ in 0..r.below(4) {
            pos.move_squares.add(MoveSq { c: Coord::new(r.below(26) as i8, r.below(15) as i8), dodge: r.below(7) as u8, gfi: r.below(4) as u8 });
        }
        pos
    }

    /// The free neighbours off the occupancy set are the ones the walk over `player_at` finds,
    /// and the step tables are `Coord::neighbours`: on every pitch square of crowded random
    /// boards (shared squares, players in the boxes, borders and corners).
    #[test]
    fn the_free_neighbours_are_the_walks() {
        for (k, n) in Coord::new(5, 5).neighbours().into_iter().enumerate() {
            assert_eq!(n, Coord::new(5, 5).add(NEIGHBOUR_DX[k], NEIGHBOUR_DY[k]));
        }
        let mut r = Rng(0x7F4A_7C15_9E37_79B9);
        let (mut seen, mut on_border) = ([0u32; 256], 0u32);
        for i in 0..3_000 {
            let mut pos = random_position(&mut r);
            // Sometimes spread over the whole pitch.
            if i % 3 == 0 {
                for slot in 0..crate::board::SLOTS as Slot {
                    if r.below(2) == 0 {
                        pos.board.set_coord(slot, Coord::new(r.below(26) as i8, r.below(15) as i8));
                    }
                }
            }
            pos.board.check().unwrap();
            for sq in 0..crate::geom::SQUARES {
                let c = Coord::from_index(sq);
                let want = free_neighbours_walk(&pos, c);
                assert_eq!(free_neighbours(pos.board.occupied_squares(), c), want, "position {i} square {c:?}");
                seen[want as usize] += 1;
                on_border += (c.x == 0 || c.x == 25 || c.y == 0 || c.y == 14) as u32;
            }
        }
        // Every one of the 256 sets occurs but those a border rules out together; many do.
        assert!(seen.iter().filter(|n| **n > 0).count() > 200 && on_border > 100_000, "{on_border}");
    }

    /// The tuned `update_move_squares` (rolls computed once a call, squares appended without a
    /// search, the list reset by its used part) leaves exactly what the first form left, entry
    /// for entry and in the same order, and answers the same; `move_squares_unported` answers
    /// the same and changes nothing.
    #[test]
    fn update_move_squares_equals_its_first_form() {
        let mut r = Rng(0x2545_F491_4F6C_DD1D);
        let (mut filled, mut dodges, mut rushes, mut unported, mut random, mut jumps, mut pass_block) = (0, 0, 0, 0, 0, 0, 0);
        for i in 0..30_000 {
            let pos = random_position(&mut r);
            let jumping = i % 7 == 0;
            let (mut a, mut b) = (pos, pos);
            let (ra, rb) = (update_move_squares(&mut a, jumping), reference(&mut b, jumping));
            assert_eq!(ra.is_err(), rb.is_err(), "position {i}");
            assert_eq!(move_squares_unported(&pos, jumping).is_err(), rb.is_err(), "position {i}");
            // The whole array (the unused entries too) and the order.
            assert_eq!(format!("{:?}", a.move_squares), format!("{:?}", b.move_squares), "position {i}");
            assert_eq!(a.move_squares.as_slice(), b.move_squares.as_slice(), "position {i}");
            let sq = b.move_squares.as_slice();
            filled += (rb.is_ok() && !sq.is_empty()) as u32;
            dodges += (rb.is_ok() && sq.iter().any(|m| m.dodge > 0)) as u32;
            rushes += (rb.is_ok() && sq.iter().any(|m| m.gfi > 0)) as u32;
            unported += rb.is_err() as u32;
            random += (rb.is_ok() && !sq.is_empty() && pos.acting.slot != NO_SLOT && pos.players[pos.acting.slot as usize].has_prop(prop::MOVES_RANDOMLY)) as u32;
            jumps += (rb.is_ok() && jumping && !sq.is_empty()) as u32;
            pass_block += (rb.is_ok() && is_pass_block(pos.g.turn_mode) && !sq.is_empty()) as u32;
        }
        // The sample reaches every branch (the pass block turn modes too); nothing is unported.
        assert!(
            filled > 700 && dodges > 500 && rushes > 400 && unported == 0 && random > 20 && jumps > 10 && pass_block > 10,
            "{filled} {dodges} {rushes} {unported} {random} {jumps} {pass_block}"
        );
    }

    /// `DodgeFrom` gives `minimum_roll_dodge_preview` for every pitch square next to the acting
    /// player's, free or not: with and without tackle zones on either square, Diving Tackle
    /// players (under both settings of the leaving-only option), Prehensile Tails, the
    /// dodger's own skills.
    #[test]
    fn the_dodge_preview_from_a_square_is_the_preview() {
        let mut r = Rng(0xD0D6_E000_F00D_1234);
        let (mut squares, mut above_two, mut dives, mut leaving) = (0u32, 0u32, 0u32, 0u32);
        for i in 0..30_000 {
            let pos = random_position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT || !pos.board.coord(slot).is_on_pitch() {
                continue;
            }
            let from = pos.board.coord(slot);
            let d = DodgeFrom::of(&pos, from);
            for to in from.neighbours() {
                if !to.is_on_pitch() {
                    continue;
                }
                let want = minimum_roll_dodge_preview(&pos, from, to);
                assert_eq!(d.minimum(&pos, to), want, "position {i} {from:?} -> {to:?}");
                squares += 1;
                above_two += (want > 2) as u32;
                let dive = has_eligible_diving_tackler(&pos, from, to);
                dives += dive as u32;
                leaving += (d.tacklers != 0 && d.leaving_only && !dive) as u32;
            }
        }
        assert!(squares > 100_000 && above_two > 50_000 && dives > 3_000 && leaving > 800, "{squares} {above_two} {dives} {leaving}");
    }
}
