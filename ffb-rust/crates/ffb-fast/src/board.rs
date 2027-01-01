//! Players on the field: slots, squares, state words (FAST_CORE_SPEC §4.2, §4.3).
//!
//! Re-expresses the player part of `ffb-model/src/model/field_model.rs` (`player_coordinates`,
//! `player_states`, `coordinate_arrival`, `arrival_counter`, `player_at`). All writes go through
//! the setters here, which keep the square table in step (F3.4).
//!
//! The chomps (`FieldModel.chomped`, chomper → chompees) are a set of pairs here, at most
//! [`CHOMPS`] (the bridge refuses a position with more, and StepChomp hands back before an add
//! that would not fit); the order of a chomper's list decides nothing (the engine reports the
//! ChompRemoved of one removal in the HashMap order of the chompee ids, whatever the list's
//! order). `set_state` and `set_coord` run the engine's `ChompRemovalObserver` (bb2025: the
//! chomps only exist there); a removal there hands its report record to the recorder's sink
//! ([`chomp_obs`], F17.1), set on recording dice only.
//!
//! Not yet carried, so the bridge must not enter a position that has it: the carried-player
//! observer of `set_player_coordinate`.

use crate::geom::{Coord, SQUARES};
use crate::pstate::PState;

/// Slots per team. Home is 0..32, away 32..64.
pub const TEAM_SLOTS: usize = 32;
pub const SLOTS: usize = 2 * TEAM_SLOTS;
pub type Slot = u8;
pub const NO_SLOT: Slot = 0xff;

#[inline]
pub const fn is_home_slot(s: Slot) -> bool {
    (s as usize) < TEAM_SLOTS
}

#[derive(Clone, Copy)]
pub struct Board {
    /// `Coord::NONE` = no entry in the engine's `player_coordinates`.
    coord: [Coord; SLOTS],
    state: [PState; SLOTS],
    /// Bit per slot: the engine's `player_states` has an entry.
    has_state: u64,
    /// The engine's `coordinate_arrival`; 0 = never stamped.
    arrival: [u32; SLOTS],
    arrival_counter: u32,
    /// Order of the player ids as strings; breaks an arrival tie as the engine's `player_at`
    /// does. Fixed for the match, also when a player is added in the game (a raised player,
    /// `steps::apothecary`): his slot keeps the rank of the unused slot it was, which is not his
    /// id's rank among the others, and the others keep their order among themselves. That
    /// never decides anything: only two players with the same arrival stamp compare ranks, and
    /// the added player takes a new stamp of his own when he is put into his box (no other
    /// slot ever has it). The bridge's comparison does not read the ranks.
    id_rank: [u8; SLOTS],
    /// Per pitch square: the slot `player_at` answers, or `NO_SLOT`.
    top: [Slot; SQUARES],
    /// Per pitch square: how many slots stand on it.
    count: [u8; SQUARES],
    /// Per team (home, away) and pitch column, bit `y`: the square's `player_at` is of that
    /// team and its state has tackle zones. Derived from `top` and `state`; kept by every
    /// write (`refresh_square`), held to the slots by `check`.
    tz: [Columns; 2],
    /// Per pitch column, bit `y`: a player stands on the square.
    occ: Columns,
    /// Bit per slot: the slot has a state whose base is BLOCKED or MOVING
    /// (`slots_with_base(BLOCKED, MOVING)`). Derived from `state` and `has_state`; kept by
    /// every write of a state, held to the slots by `check`.
    busy: u64,
    /// The chomps: `chomper << 8 | chompee`, ascending, the first `n_chomps` in use (the rest
    /// [`NO_CHOMP`]).
    chomps: [u16; CHOMPS],
    n_chomps: u8,
}

/// How many chomps the board holds.
pub const CHOMPS: usize = 8;
/// An unused chomp entry.
pub const NO_CHOMP: u16 = 0xffff;

/// A set of pitch squares: per column `x` a word with bit `y` (15 rows; bit 15 stays clear).
pub type Columns = [u16; COLS];
pub const COLS: usize = crate::geom::FIELD_WIDTH as usize;
/// The rows of a column.
pub const ROWS_MASK: u16 = 0x7fff;

/// Every square of `set` and the squares next to one (the pitch's borders end it).
#[inline]
pub fn dilate(set: &Columns) -> Columns {
    let mut tall = [0u16; COLS];
    let mut x = 0;
    while x < COLS {
        let v = set[x];
        tall[x] = (v | v << 1 | v >> 1) & ROWS_MASK;
        x += 1;
    }
    let mut out = tall;
    let mut x = 1;
    while x < COLS {
        out[x] |= tall[x - 1];
        out[x - 1] |= tall[x];
        x += 1;
    }
    out
}

impl Board {
    pub const fn new(id_rank: [u8; SLOTS]) -> Board {
        Board {
            coord: [Coord::NONE; SLOTS],
            state: [PState(0); SLOTS],
            has_state: 0,
            arrival: [0; SLOTS],
            arrival_counter: 0,
            id_rank,
            top: [NO_SLOT; SQUARES],
            count: [0; SQUARES],
            tz: [[0; COLS]; 2],
            occ: [0; COLS],
            busy: 0,
            chomps: [NO_CHOMP; CHOMPS],
            n_chomps: 0,
        }
    }

    // ── chomps ───────────────────────────────────────────────────────────────

    /// The chomps, `chomper << 8 | chompee`, ascending.
    #[inline]
    pub fn chomps(&self) -> &[u16] {
        &self.chomps[..self.n_chomps as usize]
    }

    /// Every field the same, unused entries included (F15 round 3). Implies that every reader
    /// answers the same; the converse need not hold (a slot without a state may keep an old
    /// word), so a `false` says nothing. For the refused-trial comparison: its common case, two
    /// boards copied from one another and not written, answered in one pass of word compares.
    ///
    /// (m37 r21) The arrays of newtypes (`coord`, `state`) and of arrays (`tz`) are folded into
    /// one difference word, without a branch per element: the derived `==` compared them element
    /// by element (about 180 ns of the refused trial's 330). Only fields are read (each `Coord`'s
    /// `x` and `y`, each `PState`'s word, each `u16` of `tz`), never the bytes between them, so
    /// no padding is read whatever the layout. The arrays of plain integers (`arrival`,
    /// `id_rank`, `top`, `count`, `occ`, `chomps`) have no padding and keep `==`, which is a
    /// memory compare. Debug builds hold the verdict to the field-by-field compare.
    #[inline]
    pub fn same_words(&self, o: &Board) -> bool {
        let mut d = (self.has_state ^ o.has_state) | (self.busy ^ o.busy) | (self.arrival_counter ^ o.arrival_counter) as u64 | (self.n_chomps ^ o.n_chomps) as u64;
        d |= self.coord.iter().zip(o.coord.iter()).fold(0u64, |d, (a, b)| d | ((a.x ^ b.x) as u8 | (a.y ^ b.y) as u8) as u64);
        d |= self.state.iter().zip(o.state.iter()).fold(0u64, |d, (a, b)| d | (a.0 ^ b.0) as u64);
        d |= self.tz.iter().zip(o.tz.iter()).fold(0u64, |d, (a, b)| a.iter().zip(b.iter()).fold(d, |d, (x, y)| d | (x ^ y) as u64));
        let same = d == 0
            && self.arrival == o.arrival
            && self.id_rank == o.id_rank
            && self.top == o.top
            && self.count == o.count
            && self.occ == o.occ
            && self.chomps == o.chomps;
        debug_assert_eq!(same, self.same_words_by_fields(o));
        same
    }

    /// [`Board::same_words`] field by field with the derived compares (its reference).
    #[allow(dead_code)]
    fn same_words_by_fields(&self, o: &Board) -> bool {
        self.has_state == o.has_state
            && self.arrival_counter == o.arrival_counter
            && self.busy == o.busy
            && self.n_chomps == o.n_chomps
            && self.coord == o.coord
            && self.state == o.state
            && self.arrival == o.arrival
            && self.id_rank == o.id_rank
            && self.top == o.top
            && self.count == o.count
            && self.tz == o.tz
            && self.occ == o.occ
            && self.chomps == o.chomps
    }

    /// Some chomper holds `chompee`.
    pub fn is_held(&self, chompee: Slot) -> bool {
        self.chomps().iter().any(|&p| p as u8 == chompee)
    }

    /// The chomp is held.
    pub fn holds(&self, chomper: Slot, chompee: Slot) -> bool {
        let pair = (chomper as u16) << 8 | chompee as u16;
        self.chomps().contains(&pair)
    }

    /// Puts a pair in the set, no state touched; `false` when the set is full (an existing pair
    /// is `true`).
    fn insert_pair(&mut self, pair: u16) -> bool {
        let n = self.n_chomps as usize;
        let mut at = 0;
        while at < n && self.chomps[at] < pair {
            at += 1;
        }
        if at < n && self.chomps[at] == pair {
            return true;
        }
        if n == CHOMPS {
            return false;
        }
        let mut i = n;
        while i > at {
            self.chomps[i] = self.chomps[i - 1];
            i -= 1;
        }
        self.chomps[at] = pair;
        self.n_chomps += 1;
        true
    }

    /// Takes the pair at `at` out of the set.
    fn remove_at(&mut self, at: usize) {
        let n = self.n_chomps as usize;
        let mut i = at;
        while i + 1 < n {
            self.chomps[i] = self.chomps[i + 1];
            i += 1;
        }
        self.chomps[n - 1] = NO_CHOMP;
        self.n_chomps -= 1;
    }

    /// The chompee's chomped bit goes when no chomper holds him any more (the engine writes the
    /// state map directly: no observer runs).
    fn free_if_unheld(&mut self, chompee: Slot) {
        if !self.is_held(chompee) && self.has_state >> chompee & 1 == 1 {
            let s = chompee as usize;
            // The chomped bit is neither in the base nor in `has_tacklezones`: the derived sets
            // stay.
            self.state[s] = self.state[s].change_chomped(false);
        }
    }

    /// Bridge entry: a chomp as the engine holds it, no state touched. `false`: the set is full.
    pub fn load_chomp(&mut self, chomper: Slot, chompee: Slot) -> bool {
        self.insert_pair((chomper as u16) << 8 | chompee as u16)
    }

    /// `FieldModel::add_chomp`: the pair, and the chompee's chomped bit when he has a state.
    /// `false` (nothing changed): the set is full and the pair not in it.
    pub fn add_chomp(&mut self, chomper: Slot, chompee: Slot) -> bool {
        let pair = (chomper as u16) << 8 | chompee as u16;
        if self.chomps().contains(&pair) {
            return true;
        }
        if !self.insert_pair(pair) {
            return false;
        }
        if self.has_state >> chompee & 1 == 1 {
            let s = chompee as usize;
            self.state[s] = self.state[s].change_chomped(true);
        }
        true
    }

    /// Whether `add_chomp(chomper, chompee)` fits.
    pub fn chomp_fits(&self, chomper: Slot, chompee: Slot) -> bool {
        (self.n_chomps as usize) < CHOMPS || self.holds(chomper, chompee)
    }

    /// `FieldModel::remove_chomps`: every chomp the chomper holds; each chompee no other
    /// chomper holds loses the chomped bit.
    pub fn remove_chomps(&mut self, chomper: Slot) {
        self.remove_chomps_listed(chomper);
    }

    /// [`Board::remove_chomps`] with the chompees let go (the first of the count; slot order).
    fn remove_chomps_listed(&mut self, chomper: Slot) -> ([Slot; CHOMPS], usize) {
        let mut freed = [NO_SLOT; CHOMPS];
        let mut n = 0;
        let mut at = 0;
        while at < self.n_chomps as usize {
            let p = self.chomps[at];
            if (p >> 8) as u8 == chomper {
                freed[n] = p as u8;
                n += 1;
                self.remove_at(at);
            } else {
                at += 1;
            }
        }
        for &c in &freed[..n] {
            self.free_if_unheld(c);
        }
        (freed, n)
    }

    /// `FieldModel::remove_single_chomp` / `remove_chomp`: one pair; the chompee loses the
    /// chomped bit when no other chomper holds him. `false`: the pair was not held.
    pub fn remove_chomp(&mut self, chomper: Slot, chompee: Slot) -> bool {
        let pair = (chomper as u16) << 8 | chompee as u16;
        let Some(at) = self.chomps().iter().position(|&p| p == pair) else { return false };
        self.remove_at(at);
        self.free_if_unheld(chompee);
        true
    }

    /// `FieldModel::update_chomps`: a chomper without a square loses every chomp; else each
    /// chompee not next to him (or without a square) is let go.
    fn update_chomps(&mut self, chomper: Slot) -> ([Slot; CHOMPS], usize) {
        let at = self.coord[chomper as usize];
        if at.is_none() {
            return self.remove_chomps_listed(chomper);
        }
        let mut gone = [NO_SLOT; CHOMPS];
        let mut n = 0;
        for &p in self.chomps() {
            if (p >> 8) as u8 == chomper {
                let c = self.coord[(p & 0xff) as usize];
                if c.is_none() || !at.is_adjacent(c) {
                    gone[n] = p as u8;
                    n += 1;
                }
            }
        }
        for &c in &gone[..n] {
            self.remove_chomp(chomper, c);
        }
        (gone, n)
    }

    /// `FieldModel::release_all_chomps`: the chomps the player holds, then every chomp that
    /// holds him.
    pub fn release_all_chomps(&mut self, player: Slot) {
        self.remove_chomps(player);
        let mut at = 0;
        while at < self.n_chomps as usize {
            let p = self.chomps[at];
            if p as u8 == player {
                self.remove_at(at);
            } else {
                at += 1;
            }
        }
        self.free_if_unheld(player);
    }

    /// Bit per slot: `state` answers a state whose base is BLOCKED or MOVING. The same as
    /// `slots_with_base(BLOCKED, MOVING)`, kept by the writes.
    #[inline]
    pub fn blocked_or_moving(&self) -> u64 {
        self.busy
    }

    /// The squares whose `player_at` is of the home (or away) team with tackle zones.
    #[inline]
    pub fn tacklezone_squares(&self, home_team: bool) -> &Columns {
        &self.tz[!home_team as usize]
    }

    /// The pitch squares a player stands on.
    #[inline]
    pub fn occupied_squares(&self) -> &Columns {
        &self.occ
    }

    /// How many squares next to the pitch square `c` (not `c` itself) are in `set`.
    #[inline]
    pub fn count_next_to(set: &Columns, c: Coord) -> u8 {
        Self::next_to(set, c).iter().map(|w| w.count_ones() as u8).sum()
    }

    /// The members of `set` next to the pitch square `c`, as the columns `x - 1`, `x`, `x + 1`.
    #[inline]
    pub fn next_to(set: &Columns, c: Coord) -> [u16; 3] {
        let (x, y) = (c.x as usize, c.y as u32);
        // Rows y - 1 ..= y + 1.
        let rows = ((7u32 << y) >> 1) as u16 & ROWS_MASK;
        let left = if x > 0 { set[x - 1] & rows } else { 0 };
        let right = if x + 1 < COLS { set[x + 1] & rows } else { 0 };
        [left, set[x] & rows & !(1 << y), right]
    }

    /// The derived sets of one pitch square, from its `top` and that player's state.
    #[inline]
    fn refresh_square(&mut self, i: usize) {
        let (x, bit) = (i / 15, 1u16 << (i % 15));
        let s = self.top[i];
        self.tz[0][x] &= !bit;
        self.tz[1][x] &= !bit;
        if s == NO_SLOT {
            self.occ[x] &= !bit;
        } else {
            self.occ[x] |= bit;
            if self.has_state >> s & 1 == 1 && self.state[s as usize].has_tacklezones() {
                self.tz[!is_home_slot(s) as usize][x] |= bit;
            }
        }
    }

    // ── reads ────────────────────────────────────────────────────────────────

    /// `FieldModel::player_coordinate`; `Coord::NONE` for `None`.
    #[inline]
    pub fn coord(&self, s: Slot) -> Coord {
        self.coord[s as usize]
    }

    /// `FieldModel::player_state`.
    #[inline]
    pub fn state(&self, s: Slot) -> Option<PState> {
        if self.has_state >> s & 1 == 1 {
            Some(self.state[s as usize])
        } else {
            None
        }
    }

    /// Bit per slot: `state` answers `Some`.
    #[inline]
    pub fn state_slots(&self) -> u64 {
        self.has_state
    }

    /// Bit per slot: `state` answers a state whose base is `a` or `b`. (One pass without a
    /// branch over the states; a slot without an entry holds `PState(0)` and is masked out.)
    #[inline]
    pub fn slots_with_base(&self, a: u32, b: u32) -> u64 {
        let mut m = 0u64;
        let mut s = 0;
        while s < SLOTS {
            let base = self.state[s].base();
            m |= (((base == a) | (base == b)) as u64) << s;
            s += 1;
        }
        m & self.has_state
    }

    #[inline]
    pub fn arrival(&self, s: Slot) -> u32 {
        self.arrival[s as usize]
    }

    #[inline]
    pub fn arrival_counter(&self) -> u32 {
        self.arrival_counter
    }

    /// `FieldModel::player_at` for a pitch square: the last player to arrive on it. Off the pitch
    /// (boxes hold many players) it answers by a scan, as the engine does.
    #[inline]
    pub fn player_at(&self, c: Coord) -> Slot {
        if c.is_on_pitch() {
            self.top[c.index()]
        } else if c.is_none() {
            NO_SLOT
        } else {
            self.scan_top(c)
        }
    }

    /// How many players stand on a pitch square.
    #[inline]
    pub fn count_at(&self, c: Coord) -> u8 {
        if c.is_on_pitch() {
            self.count[c.index()]
        } else {
            0
        }
    }

    fn scan_top(&self, c: Coord) -> Slot {
        let mut best = NO_SLOT;
        let mut best_key = (0u32, 0u8);
        let mut s = 0;
        while s < SLOTS {
            if self.coord[s] == c {
                let key = (self.arrival[s], self.id_rank[s]);
                if best == NO_SLOT || key > best_key {
                    best = s as Slot;
                    best_key = key;
                }
            }
            s += 1;
        }
        best
    }

    // ── writes ───────────────────────────────────────────────────────────────

    /// `FieldModel::set_player_state`.
    #[inline]
    pub fn set_state(&mut self, s: Slot, state: PState) {
        // `ChompRemovalObserver`: a changed state without tackle zones ends the player's chomps
        // (after the write, as the engine's observer runs).
        let release = self.n_chomps != 0
            && !state.has_tacklezones()
            && !(self.has_state >> s & 1 == 1 && self.state[s as usize] == state);
        self.state[s as usize] = state;
        self.has_state |= 1 << s;
        let base = state.base();
        let busy = (base == crate::pstate::BLOCKED) | (base == crate::pstate::MOVING);
        self.busy = self.busy & !(1 << s) | (busy as u64) << s;
        let c = self.coord[s as usize];
        if c.is_on_pitch() && self.top[c.index()] == s {
            self.refresh_square(c.index());
        }
        if release {
            let (freed, n) = self.remove_chomps_listed(s);
            // (F17.1) The observer's ReportChompRemoved, on recording dice only.
            if n != 0 {
                chomp_obs::observed(self, s, &freed[..n]);
            }
        }
    }

    /// `FieldModel::set_player_coordinate`: only a changed coordinate takes a new arrival stamp.
    pub fn set_coord(&mut self, s: Slot, c: Coord) {
        let old = self.coord[s as usize];
        if old == c {
            return;
        }
        self.arrival_counter += 1;
        self.arrival[s as usize] = self.arrival_counter;
        self.coord[s as usize] = c;
        self.left(old);
        if c.is_on_pitch() {
            let i = c.index();
            self.count[i] += 1;
            // The newest stamp is the largest, so the arriving player is the square's answer.
            self.top[i] = s;
            self.refresh_square(i);
        }
        // `ChompRemovalObserver`: a box ends the player's chomps, any other square lets go the
        // chompees no longer next to him.
        if self.n_chomps != 0 {
            let (freed, n) = if c.is_box() { self.remove_chomps_listed(s) } else { self.update_chomps(s) };
            // (F17.1) The observer's ReportChompRemoved, on recording dice only.
            if n != 0 {
                chomp_obs::observed(self, s, &freed[..n]);
            }
        }
    }

    /// `FieldModel::remove_player_coordinate`: the coordinate only; state and stamp stay.
    pub fn remove_coord(&mut self, s: Slot) {
        let old = self.coord[s as usize];
        self.coord[s as usize] = Coord::NONE;
        self.left(old);
    }

    /// `FieldModel::remove_player`: coordinate and state.
    pub fn remove(&mut self, s: Slot) {
        self.remove_coord(s);
        self.has_state &= !(1 << s);
        self.busy &= !(1 << s);
        self.state[s as usize] = PState(0);
    }

    /// `UtilBox::refresh_boxes`: every box column in the engine's order.
    pub fn refresh_boxes(&mut self) {
        use crate::geom::*;
        const BOXES: [i8; 14] = [
            RSV_HOME_X, RSV_AWAY_X, KO_HOME_X, KO_AWAY_X, BH_HOME_X, BH_AWAY_X, SI_HOME_X, SI_AWAY_X, RIP_HOME_X,
            RIP_AWAY_X, BAN_HOME_X, BAN_AWAY_X, MNG_HOME_X, MNG_AWAY_X,
        ];
        // One pass over the slots: per box column the rows in use and the players in it. A
        // column whose n players stand on the rows 0 .. n - 1, one each, is left as it is by
        // `refresh_box` (every player is put on the square it stands on, which `set_coord`
        // ignores); a column without players too. Only the other columns are refreshed, in
        // the same order (a refresh moves players within its own column only).
        let mut rows = [0u64; BOXES.len()];
        let mut n = [0u32; BOXES.len()];
        let mut odd = [false; BOXES.len()];
        let mut s = 0;
        while s < SLOTS {
            let c = self.coord[s];
            s += 1;
            // (Every box column is off the pitch: x < 0 or x >= 30.)
            if c.is_none() || (c.x >= 0 && c.x < 30) {
                continue;
            }
            let mut k = 0;
            while k < BOXES.len() {
                if BOXES[k] == c.x {
                    n[k] += 1;
                    if c.y >= 0 && c.y < 64 {
                        rows[k] |= 1 << c.y;
                    } else {
                        odd[k] = true;
                    }
                    break;
                }
                k += 1;
            }
        }
        let mut i = 0;
        while i < BOXES.len() {
            let packed = !odd[i] && n[i] < 64 && rows[i] == (1u64 << n[i]) - 1;
            if n[i] > 0 && !packed {
                self.refresh_box(BOXES[i]);
            }
            i += 1;
        }
    }

    /// `refresh_boxes` as it was written first: every column refreshed.
    #[cfg(test)]
    fn refresh_boxes_plain(&mut self) {
        use crate::geom::*;
        for x in [
            RSV_HOME_X, RSV_AWAY_X, KO_HOME_X, KO_AWAY_X, BH_HOME_X, BH_AWAY_X, SI_HOME_X, SI_AWAY_X, RIP_HOME_X,
            RIP_AWAY_X, BAN_HOME_X, BAN_AWAY_X, MNG_HOME_X, MNG_AWAY_X,
        ] {
            self.refresh_box(x);
        }
    }

    /// `UtilBox::refresh_box`: the column's coordinates (one per player standing there), sorted
    /// by row; the n-th of them names a square, and the player `player_at` answers for that
    /// square goes to row n.
    fn refresh_box(&mut self, box_x: i8) {
        let mut rows = [0i8; SLOTS];
        let mut n = 0;
        let mut s = 0;
        while s < SLOTS {
            let c = self.coord[s];
            if c.is_some() && c.x == box_x {
                // Insertion keeps the rows ascending (equal rows are equal squares).
                let mut at = n;
                while at > 0 && rows[at - 1] > c.y {
                    rows[at] = rows[at - 1];
                    at -= 1;
                }
                rows[at] = c.y;
                n += 1;
            }
            s += 1;
        }
        let mut y = 0;
        while y < n {
            let slot = self.player_at(Coord::new(box_x, rows[y]));
            if slot != NO_SLOT {
                self.set_coord(slot, Coord::new(box_x, y as i8));
            }
            y += 1;
        }
    }

    fn left(&mut self, old: Coord) {
        if old.is_on_pitch() {
            let i = old.index();
            self.count[i] -= 1;
            self.top[i] = if self.count[i] == 0 { NO_SLOT } else { self.scan_top(old) };
            self.refresh_square(i);
        }
    }

    /// Bridge entry: put a slot as the engine has it, stamp included, without drawing a new
    /// stamp. Call `load_done` after the last slot.
    pub fn load(&mut self, s: Slot, c: Coord, state: Option<PState>, arrival: u32) {
        self.coord[s as usize] = c;
        self.arrival[s as usize] = arrival;
        match state {
            Some(st) => self.set_state(s, st),
            None => {
                self.has_state &= !(1 << s);
                self.busy &= !(1 << s);
                self.state[s as usize] = PState(0);
            }
        }
    }

    /// `Team::players.retain` + `FieldModel::remove_player` of the player of slot `s` of a team
    /// whose players fill the slots up to `end` (exclusive): he leaves, and the team's later
    /// players move down one slot each (coordinate, state, stamp and rank: the slots of a team
    /// are the places of its list); the freed slot `end - 1` takes the removed player's rank.
    /// `false`: `s` not below `end`, `end` beyond the slots or past the team's slots, or a chomp
    /// held (nothing changed).
    pub fn remove_and_close(&mut self, s: Slot, end: Slot) -> bool {
        let (s, end) = (s as usize, end as usize);
        if s >= end || end > SLOTS || (s < TEAM_SLOTS) != (end - 1 < TEAM_SLOTS) || self.n_chomps != 0 {
            return false;
        }
        let old = *self;
        let mut rank = old.id_rank;
        let mut k = s;
        while k + 1 < end {
            rank[k] = old.id_rank[k + 1];
            k += 1;
        }
        rank[end - 1] = old.id_rank[s];
        let mut b = Board::new(rank);
        let mut k = 0;
        while k < SLOTS {
            let from = if k >= s && k + 1 < end { k + 1 } else { k };
            if k == end - 1 {
                b.load(k as Slot, Coord::NONE, None, 0);
            } else {
                let st = if old.has_state & (1 << from) != 0 { Some(old.state[from]) } else { None };
                b.load(k as Slot, old.coord[from], st, old.arrival[from]);
            }
            k += 1;
        }
        b.load_done(old.arrival_counter);
        *self = b;
        true
    }

    /// Bridge entry: the engine's counter, then the square table from the slots.
    pub fn load_done(&mut self, arrival_counter: u32) {
        self.arrival_counter = arrival_counter;
        self.top = [NO_SLOT; SQUARES];
        self.count = [0; SQUARES];
        let mut s = 0;
        while s < SLOTS {
            let c = self.coord[s];
            if c.is_on_pitch() {
                self.count[c.index()] += 1;
            }
            s += 1;
        }
        let mut i = 0;
        while i < SQUARES {
            if self.count[i] > 0 {
                self.top[i] = self.scan_top(Coord::from_index(i));
            }
            self.refresh_square(i);
            i += 1;
        }
    }

    /// F3.4: the square table agrees with the slots. For debug builds and tests.
    pub fn check(&self) -> Result<(), &'static str> {
        let n = self.n_chomps as usize;
        if n > CHOMPS
            || self.chomps[..n].windows(2).any(|w| w[0] >= w[1])
            || self.chomps[n..].iter().any(|&p| p != NO_CHOMP)
            || self.chomps[..n].iter().any(|&p| (p >> 8) as usize >= SLOTS || (p & 0xff) as usize >= SLOTS)
        {
            return Err("chomps not an ascending set of slot pairs");
        }
        if self.busy != self.slots_with_base(crate::pstate::BLOCKED, crate::pstate::MOVING) {
            return Err("blocked-or-moving set differs from the states");
        }
        let mut count = [0u8; SQUARES];
        let mut s = 0;
        while s < SLOTS {
            let c = self.coord[s];
            if c.is_on_pitch() {
                count[c.index()] += 1;
            }
            if self.arrival[s] > self.arrival_counter {
                return Err("arrival stamp above the counter");
            }
            s += 1;
        }
        let mut i = 0;
        while i < SQUARES {
            if count[i] != self.count[i] {
                return Err("square count differs from the slots");
            }
            let want = if count[i] == 0 { NO_SLOT } else { self.scan_top(Coord::from_index(i)) };
            if self.top[i] != want {
                return Err("square answer differs from the slots");
            }
            // The derived sets, from the slots alone.
            let (x, bit) = (i / 15, 1u16 << (i % 15));
            let zones = want != NO_SLOT && self.state(want).is_some_and(|st| st.has_tacklezones());
            let home = want != NO_SLOT && is_home_slot(want);
            if (self.occ[x] & bit != 0) != (want != NO_SLOT)
                || (self.tz[0][x] & bit != 0) != (zones && home)
                || (self.tz[1][x] & bit != 0) != (zones && !home)
            {
                return Err("square sets differ from the slots");
            }
            i += 1;
        }
        let mut x = 0;
        while x < COLS {
            if (self.occ[x] | self.tz[0][x] | self.tz[1][x]) & !ROWS_MASK != 0 {
                return Err("square set past the last row");
            }
            x += 1;
        }
        Ok(())
    }
}

/// (F17.1) The hook of the bb2025 `ChompRemovalObserver`'s reports. `set_state` / `set_coord`
/// have no dice: the recorder (`ffb-fast-bridge` `reports.rs`) sets a sink for the apply it
/// records (thread-local) and makes the record (`report::chomp_rec::record`); without a sink
/// (every other use of the fast core) a removal costs the test of the empty sink in the
/// removal's own cold path, and the paths without a removal are unchanged. The hook names no
/// report type: the board stays out of the rules (the cache's conversion key).
pub mod chomp_obs {
    use super::{Board, Slot};
    use std::cell::Cell;

    /// A sink: the board after the removal, the chomper and the chompees it let go.
    pub type Sink = fn(&Board, Slot, &[Slot]);

    thread_local! {
        static SINK: Cell<Option<Sink>> = const { Cell::new(None) };
    }

    /// The sink of this thread's removals (`None`: no records).
    pub fn set_sink(sink: Option<Sink>) {
        SINK.with(|s| s.set(sink));
    }

    /// A removal of `chomper` that let `freed` go: to the sink, when one is set.
    #[cold]
    #[inline(never)]
    pub fn observed(board: &Board, chomper: Slot, freed: &[Slot]) {
        if let Some(sink) = SINK.with(|s| s.get()) {
            sink(board, chomper, freed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::RSV_HOME_X;
    use crate::pstate::{self, PState};

    fn board() -> Board {
        let mut rank = [0u8; SLOTS];
        for (i, r) in rank.iter_mut().enumerate() {
            *r = i as u8;
        }
        Board::new(rank)
    }

    const UP: PState = PState(pstate::STANDING);

    /// (m37 r21) `same_words`: a copy is the same; a change to any one word of any field, at the
    /// first, a middle and the last entry of an array, differs, as the field-by-field compare
    /// says.
    #[test]
    fn same_words_sees_a_change_to_every_word_of_every_field() {
        let mut a = board();
        a.set_coord(3, Coord::new(5, 6));
        a.set_state(3, UP);
        a.set_coord(40, Coord::new(20, 2));
        a.set_state(40, UP);
        assert!(a.same_words(&a.clone()));
        let changes: [&dyn Fn(&mut Board, usize); 14] = [
            &|b, _| b.has_state ^= 1 << 7,
            &|b, _| b.arrival_counter += 1,
            &|b, _| b.busy ^= 1 << 9,
            &|b, _| b.n_chomps += 1,
            &|b, i| b.coord[i % SLOTS].x ^= 1,
            &|b, i| b.coord[i % SLOTS].y ^= 1,
            &|b, i| b.state[i % SLOTS].0 ^= 1 << 20,
            &|b, i| b.arrival[i % SLOTS] ^= 1,
            &|b, i| b.id_rank[i % SLOTS] ^= 1,
            &|b, i| b.top[i % SQUARES] ^= 1,
            &|b, i| b.count[i % SQUARES] ^= 1,
            &|b, i| b.tz[i % 2][i % COLS] ^= 1,
            &|b, i| b.occ[i % COLS] ^= 1 << 14,
            &|b, i| b.chomps[i % CHOMPS] ^= 1,
        ];
        for (k, change) in changes.iter().enumerate() {
            for i in [0, SLOTS / 2 + 1, SQUARES - 1] {
                let mut b = a;
                change(&mut b, i);
                assert!(!a.same_words(&b) && !b.same_words(&a), "field {k} entry {i}");
                assert!(!a.same_words_by_fields(&b), "field {k} entry {i}");
            }
        }
    }

    /// chomp_removal_observer.rs `coordinate_change_to_box_removes_all_chomps`,
    /// `coordinate_change_to_pitch_calls_update_chomps`, `state_change_prone_removes_chomps`,
    /// `state_change_standing_keeps_chomps`; field_model.rs `add_chomp` (the bit only on a
    /// player with a state, a pair once).
    #[test]
    fn the_chomp_observer_follows_the_chompers_writes() {
        let mut b = board();
        for s in [1, 2, 3] {
            b.set_state(s, UP);
        }
        b.set_coord(1, Coord::new(5, 5));
        b.set_coord(2, Coord::new(6, 5));
        b.set_coord(3, Coord::new(15, 5));
        assert!(b.add_chomp(1, 2) && b.add_chomp(1, 3) && b.add_chomp(1, 2));
        assert!(b.add_chomp(1, 9));
        assert_eq!(b.state(9), None);
        assert_eq!(b.chomps(), &[1 << 8 | 2, 1 << 8 | 3, 1 << 8 | 9]);
        assert!(b.state(2).unwrap().is_chomped() && b.state(3).unwrap().is_chomped());
        // The chomper moves (to the same square: no change, no update): the far and the
        // squareless chompees are let go, the one next to him stays.
        b.set_coord(1, Coord::new(5, 5));
        assert_eq!(b.n_chomps, 3);
        b.set_coord(1, Coord::new(5, 6));
        assert_eq!(b.chomps(), &[1 << 8 | 2]);
        assert!(b.state(2).unwrap().is_chomped() && !b.state(3).unwrap().is_chomped());
        // A standing state keeps the chomps; prone ends them.
        b.set_state(1, UP);
        assert_eq!(b.n_chomps, 1);
        b.set_state(1, PState(pstate::PRONE));
        assert!(b.chomps().is_empty() && !b.state(2).unwrap().is_chomped());
        // A box ends them.
        b.set_state(1, UP);
        b.add_chomp(1, 2);
        b.set_coord(1, Coord::new(RSV_HOME_X, 0));
        assert!(b.chomps().is_empty() && !b.state(2).unwrap().is_chomped());
        // The chompee's own moves do not touch the chomps he is held by.
        b.set_coord(1, Coord::new(5, 5));
        b.add_chomp(1, 2);
        b.set_coord(2, Coord::new(20, 5));
        assert!(b.holds(1, 2));
        b.check().unwrap();
    }

    /// field_model.rs `release_all_chomps_frees_both_directions` (upstream
    /// `FieldModelReleaseAllChompsTest`): both directions released, a chompee held by another
    /// chomper stays chomped, unrelated chomps stay; a player held by two chompers is freed by
    /// `remove_chomp` only when the second lets go.
    #[test]
    fn release_all_chomps_frees_both_directions() {
        let (player, chomper, chompee, other, held, u1, u2) = (1, 2, 3, 4, 5, 6, 7);
        let mut b = board();
        for s in 1..=7 {
            b.set_state(s, UP);
        }
        for (a, c) in [(chomper, player), (other, player), (player, chompee), (player, held), (other, held), (u1, u2)] {
            assert!(b.add_chomp(a, c));
        }
        b.release_all_chomps(player);
        assert!(!b.state(player).unwrap().is_chomped());
        assert!(!b.state(chompee).unwrap().is_chomped());
        assert!(b.state(held).unwrap().is_chomped());
        assert!(b.state(u2).unwrap().is_chomped());
        assert_eq!(b.chomps(), &[(other as u16) << 8 | held as u16, (u1 as u16) << 8 | u2 as u16]);
        b.release_all_chomps(8);
        assert_eq!(b.n_chomps, 2);
        b.add_chomp(u1, held);
        assert!(b.remove_chomp(other, held) && b.state(held).unwrap().is_chomped());
        assert!(!b.remove_chomp(other, held));
        assert!(b.remove_chomp(u1, held) && !b.state(held).unwrap().is_chomped());
        b.check().unwrap();
    }

    /// The set holds [`CHOMPS`] pairs: one more does not fit (nothing changes), a held pair
    /// always does.
    #[test]
    fn the_chomp_set_is_bounded() {
        let mut b = board();
        for s in 0..CHOMPS as Slot {
            assert!(b.chomp_fits(40, s) && b.add_chomp(40, s));
        }
        b.set_state(20, UP);
        assert!(!b.chomp_fits(40, 20) && !b.add_chomp(40, 20));
        assert!(!b.state(20).unwrap().is_chomped());
        assert!(b.chomp_fits(40, 3) && b.add_chomp(40, 3));
        assert!(!b.load_chomp(41, 0));
        b.check().unwrap();
    }

    #[test]
    fn a_player_is_found_on_its_square_and_not_on_the_one_it_left() {
        let mut b = board();
        b.set_coord(3, Coord::new(5, 5));
        assert_eq!(b.player_at(Coord::new(5, 5)), 3);
        b.set_coord(3, Coord::new(6, 5));
        assert_eq!(b.player_at(Coord::new(5, 5)), NO_SLOT);
        assert_eq!(b.player_at(Coord::new(6, 5)), 3);
        assert_eq!(b.arrival(3), 2);
        b.check().unwrap();
    }

    #[test]
    fn an_unchanged_coordinate_takes_no_new_stamp() {
        let mut b = board();
        b.set_coord(3, Coord::new(5, 5));
        b.set_coord(3, Coord::new(5, 5));
        assert_eq!(b.arrival(3), 1);
        assert_eq!(b.arrival_counter(), 1);
    }

    #[test]
    fn on_a_shared_square_the_last_arrival_answers() {
        let mut b = board();
        b.set_coord(1, Coord::new(5, 5));
        b.set_coord(40, Coord::new(5, 5));
        assert_eq!(b.count_at(Coord::new(5, 5)), 2);
        assert_eq!(b.player_at(Coord::new(5, 5)), 40);
        b.check().unwrap();
        // The later one leaves: the earlier one answers again.
        b.set_coord(40, Coord::new(7, 7));
        assert_eq!(b.player_at(Coord::new(5, 5)), 1);
        b.check().unwrap();
        // The earlier one comes back onto the other: now it is the last arrival.
        b.set_coord(1, Coord::new(7, 7));
        assert_eq!(b.player_at(Coord::new(7, 7)), 1);
        assert_eq!(b.player_at(Coord::new(5, 5)), NO_SLOT);
        b.check().unwrap();
    }

    #[test]
    fn unstamped_players_on_one_square_are_ordered_by_id_rank() {
        let mut rank = [0u8; SLOTS];
        rank[2] = 9;
        rank[7] = 4;
        let mut b = Board::new(rank);
        b.load(2, Coord::new(1, 1), Some(PState(pstate::STANDING)), 0);
        b.load(7, Coord::new(1, 1), Some(PState(pstate::STANDING)), 0);
        b.load_done(0);
        assert_eq!(b.player_at(Coord::new(1, 1)), 2);
        b.check().unwrap();
    }

    /// The `id_rank` invariant: a player added in the game (slot 12, the rank of an unused slot,
    /// above every player's) takes a stamp no other slot has, so whatever his rank, the squares
    /// he shares answer by stamp: an unstamped player under him, and a later arrival over him.
    #[test]
    fn an_added_players_rank_never_decides_a_square() {
        let mut rank = [0u8; SLOTS];
        for (i, r) in rank.iter_mut().enumerate() {
            *r = (SLOTS - 1 - i) as u8;
        }
        rank[12] = 63;
        let mut b = Board::new(rank);
        b.load(3, Coord::new(RSV_HOME_X, 0), Some(PState(pstate::RESERVE)), 0);
        b.load_done(5);
        b.set_state(12, PState(pstate::RESERVE));
        b.set_coord(12, Coord::new(RSV_HOME_X, 0));
        assert_eq!(b.arrival(12), 6);
        assert_eq!(b.player_at(Coord::new(RSV_HOME_X, 0)), 12);
        b.set_coord(4, Coord::new(RSV_HOME_X, 0));
        assert_eq!(b.player_at(Coord::new(RSV_HOME_X, 0)), 4);
        for s in 0..SLOTS as Slot {
            assert!(s == 12 || b.arrival(s) != b.arrival(12));
        }
        b.check().unwrap();
    }

    #[test]
    fn a_box_square_is_answered_by_scan() {
        let mut b = board();
        b.set_coord(4, Coord::new(RSV_HOME_X, 0));
        b.set_coord(5, Coord::new(RSV_HOME_X, 1));
        assert_eq!(b.player_at(Coord::new(RSV_HOME_X, 1)), 5);
        assert_eq!(b.player_at(Coord::new(RSV_HOME_X, 2)), NO_SLOT);
        assert_eq!(b.player_at(Coord::NONE), NO_SLOT);
        b.check().unwrap();
    }

    #[test]
    fn removing_the_coordinate_keeps_the_state_and_removing_the_player_drops_it() {
        let mut b = board();
        b.set_coord(4, Coord::new(3, 3));
        b.set_state(4, PState(pstate::FALLING));
        b.remove_coord(4);
        assert!(b.coord(4).is_none());
        assert_eq!(b.state(4), Some(PState(pstate::FALLING)));
        assert_eq!(b.player_at(Coord::new(3, 3)), NO_SLOT);
        // Coming back is a change: a new stamp.
        b.set_coord(4, Coord::new(3, 3));
        assert_eq!(b.arrival(4), 2);
        b.remove(4);
        assert_eq!(b.state(4), None);
        b.check().unwrap();
    }

    /// The tackle zone and occupancy sets follow every write: random placements, moves onto
    /// shared squares, removals, state changes and bridge loads, each checked against the
    /// slots (`check`), and the neighbour count against a walk over the eight squares.
    #[test]
    fn the_square_sets_follow_every_write() {
        struct Rng(u64);
        impl Rng {
            fn below(&mut self, n: u64) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0 % n
            }
        }
        fn state(r: &mut Rng) -> PState {
            let flags = [0, 0, 0, pstate::BIT_CONFUSED, pstate::BIT_HYPNOTIZED, pstate::BIT_ACTIVE];
            PState(r.below(20) as u32 | flags[r.below(6) as usize])
        }
        fn square(r: &mut Rng) -> Coord {
            match r.below(10) {
                0 => Coord::new(RSV_HOME_X, r.below(12) as i8),
                // A small patch (a border corner included), so squares are shared and crowded.
                1..=6 => Coord::new(r.below(5) as i8, r.below(5) as i8),
                _ => Coord::new(r.below(26) as i8, r.below(15) as i8),
            }
        }
        let mut r = Rng(0x1234_5678_9ABC_DEF1);
        let mut b = board();
        let (mut zones, mut shared, mut refreshed, mut kept) = (0u32, 0u32, 0u32, 0u32);
        for step in 0..60_000 {
            let s = r.below(SLOTS as u64) as Slot;
            match r.below(16) {
                0..=5 => b.set_coord(s, square(&mut r)),
                6..=10 => b.set_state(s, state(&mut r)),
                11 => b.remove_coord(s),
                12 => b.remove(s),
                13 => {
                    // The refresh that skips packed columns leaves what the plain one leaves.
                    let before = b.arrival_counter();
                    let mut plain = b;
                    plain.refresh_boxes_plain();
                    b.refresh_boxes();
                    assert_eq!(b.arrival_counter(), plain.arrival_counter(), "step {step}");
                    for t in 0..SLOTS as Slot {
                        assert_eq!((b.coord(t), b.arrival(t), b.state(t)), (plain.coord(t), plain.arrival(t), plain.state(t)), "step {step}");
                    }
                    if b.arrival_counter() != before {
                        refreshed += 1;
                    } else {
                        kept += 1;
                    }
                }
                14 => {
                    if r.below(50) == 0 {
                        // A bridge load of a fresh board.
                        let mut n = board();
                        for t in 0..SLOTS as Slot {
                            let st = if r.below(4) == 0 { None } else { Some(state(&mut r)) };
                            let c = if r.below(5) == 0 { Coord::NONE } else { square(&mut r) };
                            n.load(t, c, st, r.below(9) as u32);
                        }
                        n.load_done(9);
                        b = n;
                    }
                }
                _ => {
                    let c = b.coord(s);
                    b.set_coord(s, c);
                }
            }
            b.check().unwrap_or_else(|e| panic!("step {step}: {e}"));
            let c = if step % 2 == 0 {
                Coord::new(r.below(6) as i8, r.below(6) as i8)
            } else {
                Coord::new(r.below(26) as i8, r.below(15) as i8)
            };
            for home in [true, false] {
                let mut want = 0;
                for n in c.neighbours() {
                    if !n.is_on_pitch() {
                        continue;
                    }
                    let t = b.player_at(n);
                    if t != NO_SLOT && is_home_slot(t) == home && b.state(t).is_some_and(|st| st.has_tacklezones()) {
                        want += 1;
                    }
                }
                assert_eq!(Board::count_next_to(b.tacklezone_squares(home), c), want, "step {step}");
                zones += (want > 0) as u32;
                // `dilate`: the square or a neighbour is in the set.
                let own = b.tacklezone_squares(home)[c.x as usize] >> c.y & 1 == 1;
                assert_eq!(dilate(b.tacklezone_squares(home))[c.x as usize] >> c.y & 1 == 1, want > 0 || own, "step {step}");
            }
            shared += (b.count_at(c) > 1) as u32;
        }
        assert!(zones > 5_000 && shared > 500 && refreshed > 200 && kept > 200, "{zones} {shared} {refreshed} {kept}");
    }

    #[test]
    fn the_board_is_copied_by_value() {
        let mut a = board();
        a.set_coord(1, Coord::new(2, 2));
        let mut b = a;
        b.set_coord(1, Coord::new(3, 3));
        assert_eq!(a.player_at(Coord::new(2, 2)), 1);
        assert_eq!(b.player_at(Coord::new(2, 2)), NO_SLOT);
    }
}
