//! The route search of the move codes: `ffb-parity` `replay/mde.rs` `find_routes` (the
//! pathfinder of the full-game policy) over fixed arrays.
//!
//! Layer `k` holds the squares that have a route of exactly `k` steps strictly safer than
//! every shorter route (probability, previous square). The search, as `find_routes`:
//!
//! - at most `MA - current_move + 2` layers;
//! - the squares of a layer are expanded in (x, y) order, each to its eight neighbours in the
//!   order (-1,-1), (-1,0), (-1,1), (0,-1), (0,1), (1,-1), (1,0), (1,1); a neighbour off the
//!   pitch or with a player on it is skipped;
//! - the step is a dodge when an opponent with a tackle zone stands next to the square left
//!   (and the player does not ignore tackle zones when moving): its probability is
//!   `max(1/6, (7 - minimum) / 6)` with the minimum of [`super::route_dodge_minimum`]; the
//!   step is a rush when `current_move + k + 1 > MA`, probability `max(1/6, (7 - minimum) / 6)`
//!   with the rush minimum;
//! - a route reaching a square is kept when it beats the best probability of every shorter
//!   route there by more than 1e-12, and the first parent in expansion order that gives the
//!   layer's best probability is kept (a later one must beat it by more than 1e-12);
//! - the square of a loose ball (in play and moving) ends a route (unless
//!   [`Routes::through_ball`]: the legal lists go on through it, as the engine plays a path
//!   over the ball, and the step onto it carries the pick-up roll's probability).
//!
//! The dodge terms come from the board's tackle-zone sets, once per search (`DodgeTable`).

use crate::board::{Board, Columns, COLS, NO_SLOT, TEAM_SLOTS};
use crate::enums::SkillId;
use crate::geom::{Coord, Path, SQUARES};
use crate::props::{prop, SKILLS_USABLE_EVERY_TURN};
use crate::state::{stat, Position, SkillSet};

/// Layers the table holds: the start and up to `LAYERS - 1` steps.
pub const LAYERS: usize = 24;
/// Route cells the table holds (the start included).
pub const CELLS: usize = 4096;

const NONE: u16 = 0xffff;

/// The step directions, in the search's order.
pub const DIRS: [(i8, i8); 8] = [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)];

#[derive(Clone, Copy)]
struct Cell {
    prob: f64,
    sq: u16,
    parent: u16,
    /// The next cell of the same square (a longer route), or NONE.
    next: u16,
    layer: u8,
}

const EMPTY: Cell = Cell { prob: 0.0, sq: 0, parent: 0, next: NONE, layer: 0 };

/// The route table of one search.
pub struct Routes {
    cells: [Cell; CELLS],
    n: usize,
    head: [u16; SQUARES],
    tail: [u16; SQUARES],
    /// `head` / `tail` hold this search's chain when the stamp is this search's.
    chain: [u32; SQUARES],
    best: [f64; SQUARES],
    best_at: [u32; SQUARES],
    /// The cell of a square in the layer being built (stamp `layer_at`).
    building: [u16; SQUARES],
    building_at: [u32; SQUARES],
    /// The cells of the layer being built, while they are put in square order (a layer holds
    /// a square once).
    scratch: [Cell; SQUARES],
    epoch: u32,
    layer_epoch: u32,
    start: Coord,
    /// The search ran out of cells or layers (the table holds a prefix of the routes).
    pub overflow: bool,
    /// Layers made by the last search, the start's included.
    pub layers: usize,
    /// The last search left out a first step onto a free pitch square ([`Routes::search_with`]).
    pub masked: bool,
    /// Routes go on through the square of a loose ball (the player picks it up on the way and
    /// moves on, as the engine plays a path over it; the pick-up roll is in the route's
    /// probability). Off (the policy search's rule: the ball ends a route) unless set.
    pub through_ball: bool,
    /// The inputs and first-step mask of the last search, when it had no jumps ([`Routes::run`]).
    last: Option<(Inputs, [bool; 8])>,
}

impl Routes {
    pub fn new() -> Routes {
        Routes {
            cells: [EMPTY; CELLS],
            n: 0,
            head: [NONE; SQUARES],
            tail: [NONE; SQUARES],
            chain: [0; SQUARES],
            best: [0.0; SQUARES],
            best_at: [0; SQUARES],
            building: [NONE; SQUARES],
            building_at: [0; SQUARES],
            scratch: [EMPTY; SQUARES],
            epoch: 0,
            layer_epoch: 0,
            start: Coord::NONE,
            overflow: false,
            layers: 0,
            masked: false,
            through_ball: false,
            last: None,
        }
    }

    /// Cells of the last search (the start's included).
    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n <= 1
    }

    /// The square the routes start from.
    pub fn start(&self) -> Coord {
        self.start
    }

    /// The first (shortest) route cell of pitch square `sq`, if the square is reachable.
    #[inline]
    pub fn first(&self, sq: usize) -> Option<usize> {
        if self.chain[sq] != self.epoch || self.head[sq] == NONE {
            return None;
        }
        Some(self.head[sq] as usize)
    }

    /// The route length of a cell and the next (longer, strictly safer) cell of its square.
    #[inline]
    pub fn cell(&self, i: usize) -> (usize, Option<usize>) {
        let c = &self.cells[i];
        (c.layer as usize, (c.next != NONE).then_some(c.next as usize))
    }

    fn find(&self, sq: usize, steps: usize) -> Option<usize> {
        let mut at = self.first(sq);
        while let Some(i) = at {
            let (k, next) = self.cell(i);
            if k == steps {
                return Some(i);
            }
            at = next;
        }
        None
    }

    /// The success probability of the route of `steps` steps to `sq`.
    pub fn prob(&self, sq: usize, steps: usize) -> Option<f64> {
        self.find(sq, steps).map(|i| self.cells[i].prob)
    }

    /// The squares of the route of `steps` steps to `sq`, the start excluded (empty when there
    /// is none).
    pub fn path(&self, sq: usize, steps: usize) -> Path {
        let mut squares = [Coord::NONE; Path::CAP];
        if steps == 0 || steps > Path::CAP {
            return Path::EMPTY;
        }
        let mut at = sq;
        let mut k = steps;
        while k > 0 {
            let Some(i) = self.find(at, k) else { return Path::EMPTY };
            squares[k - 1] = Coord::from_index(at);
            at = self.cells[i].parent as usize;
            k -= 1;
        }
        if Coord::from_index(at) != self.start {
            return Path::EMPTY;
        }
        Path::from_slice(&squares[..steps]).unwrap_or(Path::EMPTY)
    }

    /// The routes of the acting player of `pos` (none without one on the pitch).
    pub fn search(&mut self, pos: &Position) {
        self.search_with(pos, [true; 8]);
    }

    /// [`Routes::search`] with the first step limited to the directions `first` allows (the
    /// squares the step takes as a first square; [`DIRS`] order). `masked` says whether any
    /// direction was left out (the table is then not the policy search's).
    pub fn search_with(&mut self, pos: &Position, first: [bool; 8]) {
        self.run(pos, first, None);
    }

    /// The routes of a jumping player: the first step is a jump to a square of `jumps` (the
    /// jump squares the step computes, with their success probabilities), which costs two
    /// squares of movement; the route goes on with ordinary steps.
    pub fn jump_search(&mut self, pos: &Position, jumps: &[(Coord, f64)]) {
        self.run(pos, [true; 8], Some(jumps));
    }

    #[inline]
    fn run(&mut self, pos: &Position, first: [bool; 8], jumps: Option<&[(Coord, f64)]>) {
        // (m37 r14) The table is a function of the search's inputs (`Inputs::of`) and of
        // `first` and the jumps only: the search below reads the position through them alone,
        // and every array it reads back is stamped with this search's epoch. So a search with
        // the inputs and first-step mask of the last one (no jumps either time) is the last
        // table, and is not run again: a declared player's list and the StepInitMoving list
        // that follows it search the same board (`a_repeated_search_is_the_fresh_table`).
        let inputs = Inputs::of(pos, self.through_ball);
        if jumps.is_none() && self.last.is_some_and(|(i, f)| f == first && i == inputs) {
            return;
        }
        self.run_inputs::<true>(&inputs, first, jumps);
        self.last = if jumps.is_none() { Some((inputs, first)) } else { None };
    }

    /// The search; `PULL` false pushes every layer (the reference of the pulled layers).
    #[cfg(test)]
    fn run_with<const PULL: bool>(&mut self, pos: &Position, first: [bool; 8], jumps: Option<&[(Coord, f64)]>) {
        let inputs = Inputs::of(pos, self.through_ball);
        self.run_inputs::<PULL>(&inputs, first, jumps);
        self.last = None;
    }

    fn run_inputs<const PULL: bool>(&mut self, inputs: &Inputs, first: [bool; 8], jumps: Option<&[(Coord, f64)]>) {
        self.masked = false;
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.chain = [0; SQUARES];
            self.best_at = [0; SQUARES];
            self.epoch = 1;
        }
        self.n = 0;
        self.overflow = false;
        self.layers = 0;
        self.start = Coord::NONE;
        let Inputs { start, ma, current_move, extra, ignores_tz, ref dodge, occ, gfi_prob, loose_ball, pick_sq, pick_prob } = *inputs;
        if !start.is_on_pitch() {
            return;
        }
        self.start = start;
        let (ma, current_move, extra) = (ma as i32, current_move as i32, extra as i32);
        // A jump is one step of two squares.
        let jump_cost = jumps.is_some() as i32;
        let mut max_steps = (ma - current_move + 2 + extra - jump_cost).max(jump_cost) as usize;
        if max_steps >= LAYERS {
            max_steps = LAYERS - 1;
            self.overflow = true;
        }
        let pick_sq = if pick_sq == u16::MAX { usize::MAX } else { pick_sq as usize };

        let s0 = start.index();
        self.cells[0] = Cell { prob: 1.0, sq: s0 as u16, parent: s0 as u16, next: NONE, layer: 0 };
        self.n = 1;
        self.best[s0] = 1.0;
        self.best_at[s0] = self.epoch;
        let mut from_lo = 0usize;
        let mut from_hi = 1usize;
        self.layers = 1;
        // For the pulled layers: the squares of the layer before, the squares with a route of
        // probability 1, the squares a dodge leaves (an opponent's zone next to them) and of
        // those the ones next to an opponent who makes dodging harder.
        let mut prev_cols = [0u16; COLS];
        prev_cols[start.x as usize] = 1 << start.y;
        let mut full = prev_cols;
        let marked_cols = around(&dodge.tz);
        let harder_cols = around(&dodge.harder);
        for k in 0..max_steps {
            self.layer_epoch = self.layer_epoch.wrapping_add(1);
            if self.layer_epoch == 0 {
                self.building_at = [0; SQUARES];
                self.layer_epoch = 1;
            }
            let lo = self.n;
            // The squares of the layer, a column word each (the order they are put in).
            let mut layer_cols = [0u16; COLS];
            let rush =current_move + k as i32 + 1 + if k > 0 { jump_cost } else { 0 } > ma;
            if let (0, Some(jumps)) = (k, jumps) {
                for &(c, p) in jumps {
                    if !c.is_on_pitch() || c == start || self.n == CELLS || self.building_at[c.index()] == self.layer_epoch {
                        continue;
                    }
                    let t = c.index();
                    let p = if t == pick_sq { p * pick_prob } else { p };
                    self.cells[self.n] = Cell { prob: p, sq: t as u16, parent: s0 as u16, next: NONE, layer: 1 };
                    self.building[t] = self.n as u16;
                    self.building_at[t] = self.layer_epoch;
                    layer_cols[c.x as usize] |= 1 << c.y;
                    self.n += 1;
                }
            }
            // From the second layer on (with room for a whole layer of cells) the layer is
            // pulled: every square that can take a cell, in square order, reads its neighbours
            // of the layer before in the order the push below meets them (the cells of a layer
            // are in square order, each expanded in `DIRS` order: for one target that is its
            // neighbours in square order). Each candidate route is judged as the push judges
            // it, so the cells, their probabilities and parents are the push's, already in
            // square order. Left out in bulk: squares off the pitch or taken, squares with a
            // route of probability 1 already (no route beats it), squares next to no cell of
            // the layer before.
            let pull = PULL && k > 0 && self.n + SQUARES <= CELLS;
            if pull {
                let mut from_cols = prev_cols;
                if k > 0 && loose_ball.is_on_pitch() {
                    from_cols[loose_ball.x as usize] &= !(1u16 << loose_ball.y);
                }
                let mut cand = [0u16; COLS];
                for x in 0..COLS {
                    let l = if x > 0 { from_cols[x - 1] } else { 0 };
                    let r = if x + 1 < COLS { from_cols[x + 1] } else { 0 };
                    let c = l | from_cols[x] | r;
                    cand[x] = (c | c << 1 | c >> 1) & !occ[x] & !full[x] & crate::board::ROWS_MASK;
                }
                for x in 0..COLS {
                    let mut bits = cand[x];
                    while bits != 0 {
                        let y = bits.trailing_zeros();
                        bits &= bits - 1;
                        let t = x * crate::geom::FIELD_HEIGHT as usize + y as usize;
                        let to = Coord::new(x as i8, y as i8);
                        let rows = ((7u32 << y) >> 1) as u16 & crate::board::ROWS_MASK;
                        // The step's probability from an unmarked square, from a marked one and
                        // from a marked one next to a harder opponent: the factors in the push's
                        // order, so the products are the same to the bit.
                        let mut tail = 1.0f64;
                        if rush {
                            tail *= gfi_prob;
                        }
                        if t == pick_sq {
                            tail *= pick_prob;
                        }
                        // (The dodge factors are made at the first marked neighbour.)
                        let mut dodged: Option<[f64; 2]> = None;
                        let (mut have, mut cp, mut cpar) = (false, 0.0f64, 0usize);
                        for fx in x.saturating_sub(1)..(x + 2).min(COLS) {
                            let mut fb = from_cols[fx] & rows;
                            if fx == x {
                                fb &= !(1u16 << y);
                            }
                            while fb != 0 {
                                let fy = fb.trailing_zeros();
                                fb &= fb - 1;
                                let f = fx * crate::geom::FIELD_HEIGHT as usize + fy as usize;
                                let step_prob = if !ignores_tz && marked_cols[fx] >> fy & 1 == 1 {
                                    let d = *dodged.get_or_insert_with(|| {
                                        let (plain, harder) = dodge.probs(to);
                                        let pick = t == pick_sq;
                                        [step_times(plain, rush, gfi_prob, pick, pick_prob), step_times(harder, rush, gfi_prob, pick, pick_prob)]
                                    });
                                    d[(harder_cols[fx] >> fy & 1) as usize]
                                } else {
                                    tail
                                };
                                let pr = self.best[f] * step_prob;
                                if self.best_at[t] == self.epoch && pr <= self.best[t] + 1e-12 {
                                    continue;
                                }
                                if !have {
                                    (have, cp, cpar) = (true, pr, f);
                                } else if pr > cp + 1e-12 {
                                    (cp, cpar) = (pr, f);
                                }
                            }
                        }
                        if have {
                            self.cells[self.n] = Cell { prob: cp, sq: t as u16, parent: cpar as u16, next: NONE, layer: (k + 1) as u8 };
                            layer_cols[x] |= 1 << y;
                            self.n += 1;
                        }
                    }
                }
            }
            for f in from_lo..from_hi {
                if pull || (k == 0 && jumps.is_some()) {
                    break;
                }
                let (at_sq, prob) = (self.cells[f].sq as usize, self.cells[f].prob);
                let at = Coord::from_index(at_sq);
                if k > 0 && at == loose_ball {
                    continue;
                }
                let needs_dodge = !ignores_tz && dodge.marked(at);
                let harder = needs_dodge && dodge.harder(at);
                for (d, (dx, dy)) in DIRS.into_iter().enumerate() {
                    let to = at.add(dx, dy);
                    if !to.is_on_pitch() || occ[to.x as usize] >> to.y & 1 == 1 {
                        continue;
                    }
                    if k == 0 && !first[d] {
                        // A first step the policy search would take is left out.
                        self.masked = true;
                        continue;
                    }
                    let mut step_prob = 1.0f64;
                    if needs_dodge {
                        step_prob *= dodge.prob(to, harder);
                    }
                    if rush {
                        step_prob *= gfi_prob;
                    }
                    let t = to.index();
                    if t == pick_sq {
                        step_prob *= pick_prob;
                    }
                    let pr = prob * step_prob;
                    if self.best_at[t] == self.epoch && pr <= self.best[t] + 1e-12 {
                        continue;
                    }
                    if self.building_at[t] == self.layer_epoch {
                        let i = self.building[t] as usize;
                        if pr > self.cells[i].prob + 1e-12 {
                            self.cells[i].prob = pr;
                            self.cells[i].parent = at_sq as u16;
                        }
                    } else {
                        if self.n == CELLS {
                            self.overflow = true;
                            continue;
                        }
                        self.cells[self.n] = Cell { prob: pr, sq: t as u16, parent: at_sq as u16, next: NONE, layer: (k + 1) as u8 };
                        self.building[t] = self.n as u16;
                        self.building_at[t] = self.layer_epoch;
                        layer_cols[to.x as usize] |= 1 << to.y;
                        self.n += 1;
                    }
                }
            }
            let hi = self.n;
            // (x, y) order for the next expansion (the pitch index is x * 15 + y): the layer's
            // squares read column by column, each cell fetched through `building`.
            if !PULL {
                // The reference: the push's cells sorted.
                self.cells[lo..hi].sort_unstable_by_key(|c| c.sq);
            } else if !pull && hi - lo > 1 {
                self.scratch[..hi - lo].copy_from_slice(&self.cells[lo..hi]);
                let mut w = lo;
                for (x, &col) in layer_cols.iter().enumerate() {
                    let mut bits = col;
                    while bits != 0 {
                        let sq = x * crate::geom::FIELD_HEIGHT as usize + bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        self.cells[w] = self.scratch[self.building[sq] as usize - lo];
                        w += 1;
                    }
                }
                debug_assert_eq!(w, hi);
            }
            for i in lo..hi {
                let sq = self.cells[i].sq as usize;
                self.best[sq] = self.cells[i].prob;
                self.best_at[sq] = self.epoch;
                if self.chain[sq] != self.epoch {
                    self.chain[sq] = self.epoch;
                    self.head[sq] = i as u16;
                } else {
                    let t = self.tail[sq] as usize;
                    self.cells[t].next = i as u16;
                }
                self.tail[sq] = i as u16;
                if self.cells[i].prob == 1.0 {
                    full[sq / crate::geom::FIELD_HEIGHT as usize] |= 1 << (sq % crate::geom::FIELD_HEIGHT as usize);
                }
            }
            prev_cols = layer_cols;
            self.layers += 1;
            from_lo = lo;
            from_hi = hi;
        }
    }

}

impl Default for Routes {
    fn default() -> Self {
        Routes::new()
    }
}

/// What the search reads of the position (m37 r14): the mover's square, movement and the
/// rush terms, the tackle-zone sets of the dodge table, the occupied squares and the loose
/// ball's terms. Two searches with equal inputs (and equal first-step masks, no jumps) make the
/// same table ([`Routes::run`]).
#[derive(Clone, Copy, PartialEq)]
struct Inputs {
    /// `Coord::NONE` without a mover on the pitch (the table is then empty).
    start: Coord,
    ma: i16,
    current_move: i16,
    /// The rushes past two (Sprint and its once-a-game form).
    extra: i16,
    ignores_tz: bool,
    dodge: DodgeTable,
    occ: Columns,
    gfi_prob: f64,
    /// The loose ball's square when it ends a route, else `Coord::NONE`.
    loose_ball: Coord,
    /// The loose ball's square index when a route goes through it with the pick-up roll, else
    /// `u16::MAX`; and that roll's probability (1 without).
    pick_sq: u16,
    pick_prob: f64,
}

impl Inputs {
    fn of(pos: &Position, through_ball: bool) -> Inputs {
        let slot = pos.acting.slot;
        let start = if slot == NO_SLOT || pos.board.state(slot).is_none() { Coord::NONE } else { pos.board.coord(slot) };
        if !start.is_on_pitch() {
            return Inputs {
                start: Coord::NONE,
                ma: 0,
                current_move: 0,
                extra: 0,
                ignores_tz: false,
                dodge: DodgeTable::EMPTY,
                occ: [0; COLS],
                gfi_prob: 0.0,
                loose_ball: Coord::NONE,
                pick_sq: u16::MAX,
                pick_prob: 1.0,
            };
        }
        let p = &pos.players[slot as usize];
        let ma = pos.ma(slot) as i16;
        let current_move = pos.acting.current_move;
        // Two rushes, and the extra ones of Sprint and its once-a-game form (`moves::has_move_left`;
        // the policy search stops at two: its table is the first `ma - move + 2` layers of this one).
        let extra = p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI) as i16 + p.has_unused_prop(&pos.used[slot as usize], prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) as i16;
        let ignores_tz = p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING);
        let dodge = DodgeTable::new(pos, slot);
        let occ = *pos.board.occupied_squares();
        let gfi_min = crate::moves::minimum_roll_gfi(pos) as f64;
        let gfi_prob = java_max(1.0 / 6.0, (7.0 - gfi_min) / 6.0);
        let loose = pos.g.ball_in_play && pos.g.ball_moving && pos.g.ball.is_on_pitch();
        let loose_ball = if loose && !through_ball { pos.g.ball } else { Coord::NONE };
        // Through the ball: the step onto it carries the pick-up roll (`pick_up::modifier_sum`,
        // `minimum_roll`; Secure the Ball rolls against 2).
        let (pick_sq, pick_prob) = if loose && through_ball {
            let agility = if pos.acting.action == Some(crate::enums::PlayerAction::SecureTheBall) { 2 } else { p.stats[stat::AG] as i32 };
            let mut sum = 0;
            if pos.g.weather == crate::enums::Weather::PouringRain && !p.has_prop(prop::IGNORE_WEATHER_WHEN_PICKING_UP) {
                sum += 1;
            }
            if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_PICKING_UP) {
                sum += Board::count_next_to(&dodge.tz, pos.g.ball) as i32;
            }
            if p.has_skill(SkillId::ExtraArms) {
                sum -= 1;
            }
            let min = crate::steps::pick_up::minimum_roll(agility, sum);
            (pos.g.ball.index() as u16, java_max(1.0 / 6.0, (7.0 - min as f64) / 6.0))
        } else {
            (u16::MAX, 1.0)
        };
        Inputs { start, ma, current_move, extra, ignores_tz, dodge, occ, gfi_prob, loose_ball, pick_sq, pick_prob }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::PropSet;
    use crate::pstate::PState;
    use crate::state::{PlayerData, SkillSet};

    fn player(pos: &mut Position, slot: u8, at: Coord) {
        pos.board.set_coord(slot, at);
        pos.board.set_state(slot, PState(1 | crate::pstate::BIT_ACTIVE));
        pos.players[slot as usize] = PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, PropSet::EMPTY);
    }

    #[test]
    fn open_pitch_ma_six() {
        let mut pos = Position::blank();
        player(&mut pos, 0, Coord::new(10, 7));
        pos.acting.slot = 0;
        let mut r = Box::new(Routes::new());
        r.search(&pos);
        assert_eq!(r.layers, 9);
        let sq = |x, y| Coord::new(x, y).index();
        assert_eq!(r.prob(sq(16, 7), 6), Some(1.0));
        assert_eq!(r.prob(sq(17, 7), 7), Some(5.0 / 6.0));
        assert_eq!(r.prob(sq(18, 7), 8), Some(5.0 / 6.0 * (5.0 / 6.0)));
        assert_eq!(r.first(sq(19, 7)), None);
        assert_eq!(r.first(sq(10, 7)), None, "the start is no target");
        // One route per square on open pitch: the shortest is also the safest.
        let (k, next) = r.cell(r.first(sq(12, 9)).unwrap());
        assert_eq!((k, next), (2, None));
        let p = r.path(sq(13, 7), 3);
        assert_eq!(p.as_slice().last(), Some(&Coord::new(13, 7)));
        assert_eq!(p.len(), 3);
    }

    fn with_prop(pos: &mut Position, slot: u8, p: crate::props::Prop) {
        let mut set = PropSet::EMPTY;
        set.0[(p.0 >> 6) as usize] |= 1 << (p.0 & 63);
        let d = &mut pos.players[slot as usize];
        *d = PlayerData::new(d.stats, SkillSet::EMPTY, set);
    }

    /// The table's dodge terms are the per-square scans of `legal::route_dodge_minimum` and
    /// `legal::marked`, for every pair of neighbouring squares, with opponents that make
    /// dodging harder, without a zone for dodging, at the pitch edges and prone.
    #[test]
    fn the_dodge_table_is_the_per_square_scan() {
        let mut pos = Position::blank();
        player(&mut pos, 0, Coord::new(10, 7));
        player(&mut pos, 32, Coord::new(11, 7));
        player(&mut pos, 33, Coord::new(9, 9));
        player(&mut pos, 34, Coord::new(12, 5));
        player(&mut pos, 35, Coord::new(0, 0));
        player(&mut pos, 36, Coord::new(25, 14));
        player(&mut pos, 37, Coord::new(8, 6));
        player(&mut pos, 1, Coord::new(10, 9));
        with_prop(&mut pos, 33, prop::MAKES_DODGING_HARDER);
        with_prop(&mut pos, 34, prop::HAS_NO_TACKLEZONE_FOR_DODGING);
        // Prone: no tackle zone.
        pos.board.set_state(37, PState(crate::pstate::PRONE | crate::pstate::BIT_ACTIVE));
        for mover in [0u8, 32] {
            pos.acting.slot = mover;
            let t = DodgeTable::new(&pos, mover);
            let opp_home = !crate::board::is_home_slot(mover);
            for x in 0..26 {
                for y in 0..15 {
                    let at = Coord::new(x, y);
                    assert_eq!(t.marked(at), super::super::marked(&pos, opp_home, at), "{at:?}");
                    let harder = t.harder(at);
                    for (dx, dy) in DIRS {
                        let to = at.add(dx, dy);
                        if !to.is_on_pitch() {
                            continue;
                        }
                        let min = super::super::route_dodge_minimum(&pos, at, to);
                        let want = java_max(1.0 / 6.0, (7.0 - min as f64) / 6.0);
                        assert_eq!(t.prob(to, harder), want, "{mover} {at:?} {to:?}");
                    }
                }
            }
        }
    }

    /// Through a loose ball the step onto it carries the pick-up roll (AG 3: 3+, two in three;
    /// with Extra Arms 2+); a route around the ball stays safe.
    #[test]
    fn a_route_over_the_ball_carries_the_pick_up() {
        let mut pos = Position::blank();
        player(&mut pos, 0, Coord::new(10, 7));
        pos.acting.slot = 0;
        pos.g.ball = Coord::new(12, 7);
        pos.g.ball_in_play = true;
        pos.g.ball_moving = true;
        let sq = |x, y| Coord::new(x, y).index();
        let mut r = Box::new(Routes::new());
        r.search(&pos);
        assert_eq!(r.prob(sq(12, 7), 2), Some(1.0), "the policy form: no pick-up, the ball ends a route");
        r.through_ball = true;
        r.search(&pos);
        assert_eq!(r.prob(sq(12, 7), 2), Some(4.0 / 6.0));
        assert_eq!(r.prob(sq(13, 7), 3), Some(1.0), "around the ball");
        assert_eq!(r.prob(sq(14, 7), 4), Some(1.0));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ExtraArms);
        pos.players[0] = PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
        r.search(&pos);
        assert_eq!(r.prob(sq(12, 7), 2), Some(5.0 / 6.0));
    }

    /// Two tables are the same: the counters and flags, every cell (probability to the bit,
    /// square, parent, next cell, layer) and every square's first cell.
    fn same_table(a: &Routes, b: &Routes) -> bool {
        if (a.n, a.layers, a.overflow, a.masked, a.start) != (b.n, b.layers, b.overflow, b.masked, b.start) {
            return false;
        }
        let cell = |c: &Cell| (c.prob.to_bits(), c.sq, c.parent, c.next, c.layer);
        (0..a.n).all(|i| cell(&a.cells[i]) == cell(&b.cells[i])) && (0..SQUARES).all(|sq| a.first(sq) == b.first(sq))
    }

    /// The pulled layers give the table of the push, cell for cell, on random crowded boards
    /// (`moves::tests::random_position`: players in a five-by-five window, any state, random
    /// skills, movement, steps taken, weather), through the ball and not, with random first-step
    /// masks and as jump searches.
    #[test]
    fn the_pulled_layers_are_the_push() {
        let mut r = crate::moves::tests::Rng(0x0075_7E5E_A2C4_0001);
        let (mut a, mut b) = (Box::new(Routes::new()), Box::new(Routes::new()));
        let (mut searched, mut cells, mut dodges, mut long) = (0u32, 0u64, 0u32, 0u32);
        for i in 0..40_000u32 {
            let mut pos = crate::moves::tests::random_position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT || pos.board.state(slot).is_none() || !pos.board.coord(slot).is_on_pitch() {
                continue;
            }
            if r.below(2) == 0 {
                // An open board: the others spread over the pitch, a mover with movement.
                for s in 0..crate::board::SLOTS as u8 {
                    let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                    if s != slot && pos.board.coord(s).is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
                        pos.board.set_coord(s, c);
                    }
                }
                pos.acting.current_move = r.below(3) as i16;
                pos.players[slot as usize].stats[stat::MA] = 4 + r.below(6) as i8;
            }
            if r.below(4) == 0 {
                pos.g.ball = Coord::new(r.below(26) as i8, r.below(15) as i8);
                pos.g.ball_in_play = true;
                pos.g.ball_moving = true;
            }
            let through = r.below(2) == 0;
            a.through_ball = through;
            b.through_ball = through;
            let mut first = [true; 8];
            if r.below(4) == 0 {
                for f in &mut first {
                    *f = r.below(3) != 0;
                }
            }
            let mut jumps = [(Coord::NONE, 0.0f64); 6];
            let jump = r.below(8) == 0;
            for j in &mut jumps {
                *j = (Coord::new(r.below(26) as i8, r.below(15) as i8), [1.0, 0.5, 2.0 / 3.0][r.below(3) as usize]);
            }
            let jumps = jump.then_some(&jumps[..]);
            a.run_with::<true>(&pos, first, jumps);
            b.run_with::<false>(&pos, first, jumps);
            assert!(same_table(&a, &b), "case {i}: the pulled table differs from the push's");
            searched += 1;
            cells += a.n as u64;
            dodges += (0..a.n).any(|c| a.cells[c].prob < 1.0) as u32;
            long += (a.layers > 8) as u32;
        }
        println!("ROUTES pull==push searches={searched} cells={cells} with a risky route {dodges}, more than 8 layers {long}");
        assert!(searched > 10_000 && dodges > 5_000 && long > 1_000, "{searched} {dodges} {long}");
    }

    /// (m37 r14) A search that reuses the last table (equal inputs and first-step mask) gives the
    /// table a fresh search makes, on random positions searched one after another: half the time
    /// the same position again, else a position changed in one input of the search (a player
    /// moved, knocked down or added, the mover's movement, the ball, the weather, the first-step
    /// mask, the through-ball rule) or in one it does not read; and jump searches between.
    #[test]
    fn a_repeated_search_is_the_fresh_table() {
        let mut r = crate::moves::tests::Rng(0x0075_7E5E_A2C4_0003);
        let (mut cached, mut fresh) = (Box::new(Routes::new()), Box::new(Routes::new()));
        let (mut reused, mut searched) = (0u32, 0u32);
        let mut pos = crate::moves::tests::random_position(&mut r);
        let mut first = [true; 8];
        for i in 0..40_000u32 {
            match r.below(12) {
                0..=5 => {}
                6 => pos = crate::moves::tests::random_position(&mut r),
                7 => {
                    // A player moved (the mover too, sometimes).
                    let s = r.below(crate::board::SLOTS as u64) as u8;
                    let c =Coord::new(r.below(26) as i8, r.below(15) as i8);
                    if pos.board.coord(s).is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
                        pos.board.set_coord(s, c);
                    }
                }
                8 => {
                    let s = r.below(crate::board::SLOTS as u64) as u8;
                    if pos.board.state(s).is_some() {
                        pos.board.set_state(s, crate::pstate::PState(crate::pstate::PRONE | crate::pstate::BIT_ACTIVE));
                    }
                }
                9 => pos.acting.current_move = r.below(4) as i16,
                10 => {
                    pos.g.ball = Coord::new(r.below(26) as i8, r.below(15) as i8);
                    pos.g.ball_in_play = r.below(4) != 0;
                    pos.g.ball_moving = r.below(2) == 0;
                    pos.g.weather = [crate::enums::Weather::Nice, crate::enums::Weather::PouringRain][r.below(2) as usize];
                }
                _ => {
                    // Not of the position: the mask and the through-ball rule.
                    if r.below(2) == 0 {
                        first = [true; 8];
                        for f in &mut first {
                            *f = r.below(4) != 0;
                        }
                    }
                    if r.below(3) == 0 {
                        cached.through_ball = !cached.through_ball;
                    }
                }
            }
            fresh.through_ball = cached.through_ball;
            if r.below(20) == 0 {
                let jumps = [(Coord::new(r.below(26) as i8, r.below(15) as i8), 0.5)];
                cached.jump_search(&pos, &jumps);
                fresh.run_with::<true>(&pos, [true; 8], Some(&jumps));
                assert!(same_table(&cached, &fresh), "case {i}: a jump search");
                continue;
            }
            let before = cached.epoch;
            cached.search_with(&pos, first);
            fresh.run_with::<true>(&pos, first, None);
            assert!(same_table(&cached, &fresh), "case {i}: the reused or searched table differs from a fresh one");
            if cached.epoch == before {
                reused += 1;
            } else {
                searched += 1;
            }
        }
        println!("ROUTES reuse reused={reused} searched={searched}");
        assert!(reused > 10_000 && searched > 5_000, "{reused} {searched}");
    }

    /// The pulled layers against the push, timed in one process on the same boards (release
    /// build: `cargo test --release -- --ignored probe_pull_cost --nocapture`).
    #[test]
    #[ignore]
    fn probe_pull_cost() {
        let mut r = crate::moves::tests::Rng(0x0075_7E5E_A2C4_0002);
        let (mut a, mut b) = (Box::new(Routes::new()), Box::new(Routes::new()));
        a.through_ball = true;
        b.through_ball = true;
        let (mut pull_ns, mut push_ns, mut boards, mut cells) = (0u128, 0u128, 0u32, 0u64);
        while boards < 2_000 {
            let mut pos = crate::moves::tests::random_position(&mut r);
            let slot = pos.acting.slot;
            if slot == NO_SLOT || pos.board.state(slot).is_none() || !pos.board.coord(slot).is_on_pitch() {
                continue;
            }
            // An open board, as in play: the others spread over the pitch.
            for s in 0..crate::board::SLOTS as u8 {
                let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                if s != slot && pos.board.coord(s).is_on_pitch() && pos.board.player_at(c) == NO_SLOT {
                    pos.board.set_coord(s, c);
                }
            }
            pos.acting.current_move = 0;
            pos.players[slot as usize].stats[stat::MA] = 6;
            let (mut best_pull, mut best_push) = (u128::MAX, u128::MAX);
            for _ in 0..8 {
                let t = std::time::Instant::now();
                a.run_with::<true>(std::hint::black_box(&pos), [true; 8], None);
                best_pull = best_pull.min(t.elapsed().as_nanos());
                let t = std::time::Instant::now();
                b.run_with::<false>(std::hint::black_box(&pos), [true; 8], None);
                best_push = best_push.min(t.elapsed().as_nanos());
            }
            pull_ns += best_pull;
            push_ns += best_push;
            cells += a.n as u64;
            boards += 1;
        }
        println!(
            "PROBE routes boards={boards} cells/search={:.0} pull {:.0} ns push {:.0} ns",
            cells as f64 / boards as f64,
            pull_ns as f64 / boards as f64,
            push_ns as f64 / boards as f64
        );
    }

    #[test]
    fn a_marked_start_dodges_and_a_detour_is_kept_when_safer() {
        let mut pos = Position::blank();
        player(&mut pos, 0, Coord::new(10, 7));
        player(&mut pos, 32, Coord::new(11, 7));
        pos.acting.slot = 0;
        let mut r = Box::new(Routes::new());
        r.search(&pos);
        // Leaving a marked square: a dodge, AG 3 plus one tackle zone on the target when it is
        // next to the marker: 4+ (1/2), else 3+ (2/3).
        let sq = |x, y| Coord::new(x, y).index();
        assert_eq!(r.prob(sq(9, 7), 1), Some(4.0 / 6.0));
        assert_eq!(r.prob(sq(10, 8), 1), Some(3.0 / 6.0));
        assert!(r.overflow == false);
    }
}

/// The dodge terms of one search, from the board's tackle-zone sets: the squares of the
/// opponents with a tackle zone (`marked`), of those whose zone counts for a dodge, and of those
/// that make dodging harder; and the mover's minimum before the zones.
#[derive(Clone, Copy, PartialEq)]
struct DodgeTable {
    tz: Columns,
    dodge_tz: Columns,
    harder: Columns,
    base: i32,
    count_zones: bool,
    /// `max(1/6, (7 - min) / 6)` by `min` (`min` of 7 and more: 1/6), made by the same
    /// operations as the step's.
    by_min: [f64; 8],
}

impl DodgeTable {
    /// The table of no search (no mover on the pitch).
    const EMPTY: DodgeTable = DodgeTable { tz: [0; COLS], dodge_tz: [0; COLS], harder: [0; COLS], base: 0, count_zones: false, by_min: [0.0; 8] };

    fn new(pos: &Position, slot: crate::board::Slot) -> DodgeTable {
        let opp_home = !crate::board::is_home_slot(slot);
        let tz = *pos.board.tacklezone_squares(opp_home);
        let mut dodge_tz = tz;
        let mut harder = [0u16; COLS];
        let first = if opp_home { 0 } else { TEAM_SLOTS };
        let mut slots = pos.board.state_slots() >> first & 0xffff_ffff;
        while slots != 0 {
            let s = (first + slots.trailing_zeros() as usize) as crate::board::Slot;
            slots &= slots - 1;
            let c = pos.board.coord(s);
            if !c.is_on_pitch() || tz[c.x as usize] >> c.y & 1 == 0 || pos.board.player_at(c) != s {
                continue;
            }
            let o = &pos.players[s as usize];
            if o.has_prop(prop::HAS_NO_TACKLEZONE_FOR_DODGING) {
                dodge_tz[c.x as usize] &= !(1 << c.y);
            }
            if o.has_prop(prop::MAKES_DODGING_HARDER) {
                harder[c.x as usize] |= 1 << c.y;
            }
        }
        let p = &pos.players[slot as usize];
        let every_turn = |s: SkillId| SkillSet(SKILLS_USABLE_EVERY_TURN).has(s);
        let mut base = p.stats[stat::AG] as i32;
        for s in [SkillId::TwoHeads, SkillId::Titchy] {
            if p.has_skill(s) && every_turn(s) {
                base -= 1;
            }
        }
        let mut by_min = [0.0; 8];
        for (min, p) in by_min.iter_mut().enumerate() {
            *p = java_max(1.0 / 6.0, (7.0 - min as f64) / 6.0);
        }
        DodgeTable { tz, dodge_tz, harder, base, count_zones: !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING), by_min }
    }

    /// An opponent with a tackle zone stands next to `c`.
    #[inline]
    fn marked(&self, c: Coord) -> bool {
        Board::next_to(&self.tz, c) != [0; 3]
    }

    /// An opponent that makes dodging harder stands next to `c`.
    #[inline]
    fn harder(&self, c: Coord) -> bool {
        Board::next_to(&self.harder, c) != [0; 3]
    }

    /// The success probability of a dodge to `to` (`legal::route_dodge_minimum`).
    #[inline]
    fn prob(&self, to: Coord, harder: bool) -> f64 {
        let zones = if self.count_zones { Board::count_next_to(&self.dodge_tz, to) as i32 } else { 0 };
        let min = (self.base + zones + harder as i32).max(2);
        self.by_min[min.min(7) as usize]
    }

    /// [`DodgeTable::prob`] to `to` without and with a harder opponent, the zones counted once.
    #[inline]
    fn probs(&self, to: Coord) -> (f64, f64) {
        let zones = if self.count_zones { Board::count_next_to(&self.dodge_tz, to) as i32 } else { 0 };
        let min = self.base + zones;
        (self.by_min[min.clamp(2, 7) as usize], self.by_min[(min + 1).clamp(2, 7) as usize])
    }
}

/// A step's probability with a dodge of `dodge`: the push's product, factor by factor.
#[inline]
fn step_times(dodge: f64, rush: bool, gfi_prob: f64, pick: bool, pick_prob: f64) -> f64 {
    let mut p = 1.0f64;
    p *= dodge;
    if rush {
        p *= gfi_prob;
    }
    if pick {
        p *= pick_prob;
    }
    p
}

/// The pitch squares with a member of `set` next to them (not counting the square itself):
/// `Board::next_to(set, c) != [0; 3]` for every square at once.
#[inline]
fn around(set: &Columns) -> Columns {
    let mut out = [0u16; COLS];
    for x in 0..COLS {
        let l = if x > 0 { set[x - 1] } else { 0 };
        let r = if x + 1 < COLS { set[x + 1] } else { 0 };
        let side = l | r;
        out[x] = (side | side << 1 | side >> 1 | set[x] << 1 | set[x] >> 1) & crate::board::ROWS_MASK;
    }
    out
}

/// `Math.max(a, b)` for the non-NaN values of the search.
#[inline]
fn java_max(a: f64, b: f64) -> f64 {
    if a >= b {
        a
    } else {
        b
    }
}
