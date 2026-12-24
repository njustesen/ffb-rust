//! Players on the field: slots, squares, state words (FAST_CORE_SPEC §4.2, §4.3).
//!
//! Re-expresses the player part of `ffb-model/src/model/field_model.rs` (`player_coordinates`,
//! `player_states`, `coordinate_arrival`, `arrival_counter`, `player_at`). All writes go through
//! the setters here, which keep the square table in step (F3.4).
//!
//! Not yet carried, so the bridge must not enter a position that has them: the carried-player
//! observer and the chomp observer of `set_player_coordinate` / `set_player_state`.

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
}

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
        }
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
        self.state[s as usize] = state;
        self.has_state |= 1 << s;
        let base = state.base();
        let busy = (base == crate::pstate::BLOCKED) | (base == crate::pstate::MOVING);
        self.busy = self.busy & !(1 << s) | (busy as u64) << s;
        let c = self.coord[s as usize];
        if c.is_on_pitch() && self.top[c.index()] == s {
            self.refresh_square(c.index());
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
