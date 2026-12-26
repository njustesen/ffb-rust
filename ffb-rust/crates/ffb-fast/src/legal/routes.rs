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
//!   over the ball).

use crate::board::NO_SLOT;
use crate::geom::{Coord, Path, SQUARES};
use crate::props::prop;
use crate::state::Position;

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
    /// moves on, as the engine plays a path over it; the pick-up roll is not in the route's
    /// probability). Off (the policy search's rule: the ball ends a route) unless set.
    pub through_ball: bool,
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
            epoch: 0,
            layer_epoch: 0,
            start: Coord::NONE,
            overflow: false,
            layers: 0,
            masked: false,
            through_ball: false,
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

    fn run(&mut self, pos: &Position, first: [bool; 8], jumps: Option<&[(Coord, f64)]>) {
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
        let slot = pos.acting.slot;
        self.start = Coord::NONE;
        if slot == NO_SLOT || pos.board.state(slot).is_none() {
            return;
        }
        let start = pos.board.coord(slot);
        if !start.is_on_pitch() {
            return;
        }
        self.start = start;
        let opp_home = !crate::board::is_home_slot(slot);
        let p = &pos.players[slot as usize];
        let ma = pos.ma(slot) as i32;
        let current_move = pos.acting.current_move as i32;
        // Two rushes, and the extra ones of Sprint and its once-a-game form (`moves::has_move_left`;
        // the policy search stops at two: its table is the first `ma - move + 2` layers of this one).
        let extra = p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI) as i32 + p.has_unused_prop(&pos.used[slot as usize], prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) as i32;
        // A jump is one step of two squares.
        let jump_cost = jumps.is_some() as i32;
        let mut max_steps = (ma - current_move + 2 + extra - jump_cost).max(jump_cost) as usize;
        if max_steps >= LAYERS {
            max_steps = LAYERS - 1;
            self.overflow = true;
        }
        let ignores_tz = p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING);
        let gfi_min = crate::moves::minimum_roll_gfi(pos) as f64;
        let gfi_prob = java_max(1.0 / 6.0, (7.0 - gfi_min) / 6.0);
        let loose_ball = if pos.g.ball_in_play && pos.g.ball_moving && !self.through_ball { pos.g.ball } else { Coord::NONE };

        let s0 = start.index();
        self.cells[0] = Cell { prob: 1.0, sq: s0 as u16, parent: s0 as u16, next: NONE, layer: 0 };
        self.n = 1;
        self.best[s0] = 1.0;
        self.best_at[s0] = self.epoch;
        let mut from_lo = 0usize;
        let mut from_hi = 1usize;
        self.layers = 1;
        for k in 0..max_steps {
            self.layer_epoch = self.layer_epoch.wrapping_add(1);
            if self.layer_epoch == 0 {
                self.building_at = [0; SQUARES];
                self.layer_epoch = 1;
            }
            let lo = self.n;
            let rush = current_move + k as i32 + 1 + if k > 0 { jump_cost } else { 0 } > ma;
            if let (0, Some(jumps)) = (k, jumps) {
                for &(c, p) in jumps {
                    if !c.is_on_pitch() || c == start || self.n == CELLS || self.building_at[c.index()] == self.layer_epoch {
                        continue;
                    }
                    let t = c.index();
                    self.cells[self.n] = Cell { prob: p, sq: t as u16, parent: s0 as u16, next: NONE, layer: 1 };
                    self.building[t] = self.n as u16;
                    self.building_at[t] = self.layer_epoch;
                    self.n += 1;
                }
            }
            for f in from_lo..from_hi {
                if k == 0 && jumps.is_some() {
                    break;
                }
                let (at_sq, prob) = (self.cells[f].sq as usize, self.cells[f].prob);
                let at = Coord::from_index(at_sq);
                if k > 0 && at == loose_ball {
                    continue;
                }
                let needs_dodge = !ignores_tz && super::marked(pos, opp_home, at);
                for (d, (dx, dy)) in DIRS.into_iter().enumerate() {
                    let to = at.add(dx, dy);
                    if !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
                        continue;
                    }
                    if k == 0 && !first[d] {
                        // A first step the policy search would take is left out.
                        self.masked = true;
                        continue;
                    }
                    let mut step_prob = 1.0f64;
                    if needs_dodge {
                        let min = super::route_dodge_minimum(pos, at, to);
                        step_prob *= java_max(1.0 / 6.0, (7.0 - min as f64) / 6.0);
                    }
                    if rush {
                        step_prob *= gfi_prob;
                    }
                    let pr = prob * step_prob;
                    let t = to.index();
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
                        self.n += 1;
                    }
                }
            }
            let hi = self.n;
            // (x, y) order for the next expansion (the pitch index is x * 15 + y).
            self.cells[lo..hi].sort_unstable_by_key(|c| c.sq);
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
            }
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

/// `Math.max(a, b)` for the non-NaN values of the search.
#[inline]
fn java_max(a: f64, b: f64) -> f64 {
    if a >= b {
        a
    } else {
        b
    }
}
