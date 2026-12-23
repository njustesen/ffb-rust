//! Squares and directions (FAST_CORE_SPEC §4.3).
//!
//! Re-expresses `ffb-model/src/types/field_coordinate.rs` (`FieldCoordinate`) on two bytes. The
//! values are the existing engine's own: pitch squares are x 0..=25, y 0..=14, and the off-pitch
//! boxes keep the engine's x values (reserves -1 / 30, knocked out -2 / 31, ...), so the bridge
//! needs no table.

pub const FIELD_WIDTH: i8 = 26;
pub const FIELD_HEIGHT: i8 = 15;
/// Pitch squares.
pub const SQUARES: usize = 390;

pub const RSV_HOME_X: i8 = -1;
pub const KO_HOME_X: i8 = -2;
pub const BH_HOME_X: i8 = -3;
pub const SI_HOME_X: i8 = -4;
pub const RIP_HOME_X: i8 = -5;
pub const BAN_HOME_X: i8 = -6;
pub const MNG_HOME_X: i8 = -7;
pub const RSV_AWAY_X: i8 = 30;
pub const KO_AWAY_X: i8 = 31;
pub const BH_AWAY_X: i8 = 32;
pub const SI_AWAY_X: i8 = 33;
pub const RIP_AWAY_X: i8 = 34;
pub const BAN_AWAY_X: i8 = 35;
pub const MNG_AWAY_X: i8 = 36;

/// A position on or off the pitch. `Coord::NONE` stands for the existing engine's `None`
/// (a player with no coordinate, no ball square).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Coord {
    pub x: i8,
    pub y: i8,
}

/// A list of squares in order: a move path (the engine's `MOVE_STACK`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Path {
    n: u8,
    sq: [Coord; Path::CAP],
}

impl Path {
    pub const CAP: usize = 32;
    pub const EMPTY: Path = Path { n: 0, sq: [Coord::NONE; Path::CAP] };

    /// `None` when the squares do not fit.
    pub fn from_slice(squares: &[Coord]) -> Option<Path> {
        if squares.len() > Path::CAP {
            return None;
        }
        let mut p = Path::EMPTY;
        p.sq[..squares.len()].copy_from_slice(squares);
        p.n = squares.len() as u8;
        Some(p)
    }

    #[inline]
    pub fn as_slice(&self) -> &[Coord] {
        &self.sq[..self.n as usize]
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.n as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// The first `len` squares.
    pub fn truncated(&self, len: usize) -> Path {
        let mut p = *self;
        if len < p.n as usize {
            let mut i = len;
            while i < p.n as usize {
                p.sq[i] = Coord::NONE;
                i += 1;
            }
            p.n = len as u8;
        }
        p
    }

    /// Takes the first square off (`Vec::remove(0)`).
    pub fn pop_front(&mut self) -> Option<Coord> {
        if self.n == 0 {
            return None;
        }
        let first = self.sq[0];
        let n = self.n as usize;
        self.sq.copy_within(1..n, 0);
        self.sq[n - 1] = Coord::NONE;
        self.n -= 1;
        Some(first)
    }
}

impl Coord {
    pub const NONE: Coord = Coord { x: i8::MIN, y: i8::MIN };

    #[inline]
    pub const fn new(x: i8, y: i8) -> Coord {
        Coord { x, y }
    }

    /// The coordinate in one payload word (`Entry::p`, `Param::v`).
    #[inline]
    pub const fn pack(self) -> i16 {
        ((self.x as i16) << 8) | (self.y as u8 as i16)
    }

    /// The coordinate of [`Coord::pack`].
    #[inline]
    pub const fn unpack(v: i16) -> Coord {
        Coord { x: (v >> 8) as i8, y: v as i8 }
    }

    #[inline]
    pub const fn is_none(self) -> bool {
        self.x == i8::MIN
    }

    #[inline]
    pub const fn is_some(self) -> bool {
        self.x != i8::MIN
    }

    /// `FieldCoordinate::is_on_pitch`.
    #[inline]
    pub const fn is_on_pitch(self) -> bool {
        self.x >= 0 && self.x < FIELD_WIDTH && self.y >= 0 && self.y < FIELD_HEIGHT
    }

    /// `FieldCoordinate::is_box_coordinate`.
    #[inline]
    pub const fn is_box(self) -> bool {
        matches!(
            self.x,
            RSV_HOME_X | RSV_AWAY_X | KO_HOME_X | KO_AWAY_X | BH_HOME_X | BH_AWAY_X | SI_HOME_X
                | SI_AWAY_X | RIP_HOME_X | RIP_AWAY_X | BAN_HOME_X | BAN_AWAY_X | MNG_HOME_X
                | MNG_AWAY_X
        )
    }

    /// Index of a pitch square in a 390-entry table. Only for `is_on_pitch` squares.
    #[inline]
    pub const fn index(self) -> usize {
        self.x as usize * FIELD_HEIGHT as usize + self.y as usize
    }

    /// The pitch square of a table index.
    #[inline]
    pub const fn from_index(i: usize) -> Coord {
        Coord { x: (i / FIELD_HEIGHT as usize) as i8, y: (i % FIELD_HEIGHT as usize) as i8 }
    }

    /// `FieldCoordinate::add`.
    #[inline]
    pub const fn add(self, dx: i8, dy: i8) -> Coord {
        Coord { x: self.x + dx, y: self.y + dy }
    }

    /// `FieldCoordinate::distance_in_steps`: Chebyshev distance.
    #[inline]
    pub const fn distance_in_steps(self, other: Coord) -> i32 {
        let dx = (self.x as i32 - other.x as i32).abs();
        let dy = (self.y as i32 - other.y as i32).abs();
        if dx > dy {
            dx
        } else {
            dy
        }
    }

    /// `FieldCoordinate::is_adjacent`.
    #[inline]
    pub const fn is_adjacent(self, other: Coord) -> bool {
        self.distance_in_steps(other) == 1
    }

    /// `FieldCoordinate::transform`: mirror across the centre line; a box maps to the other
    /// team's box.
    pub const fn transform(self) -> Coord {
        let x = match self.x {
            RSV_HOME_X => RSV_AWAY_X,
            KO_HOME_X => KO_AWAY_X,
            BH_HOME_X => BH_AWAY_X,
            SI_HOME_X => SI_AWAY_X,
            RIP_HOME_X => RIP_AWAY_X,
            BAN_HOME_X => BAN_AWAY_X,
            MNG_HOME_X => MNG_AWAY_X,
            RSV_AWAY_X => RSV_HOME_X,
            KO_AWAY_X => KO_HOME_X,
            BH_AWAY_X => BH_HOME_X,
            SI_AWAY_X => SI_HOME_X,
            RIP_AWAY_X => RIP_HOME_X,
            BAN_AWAY_X => BAN_HOME_X,
            MNG_AWAY_X => MNG_HOME_X,
            x => FIELD_WIDTH - 1 - x,
        };
        Coord { x, y: self.y }
    }

    /// `FieldCoordinate::direction_to`: `None` for the same square.
    pub const fn direction_to(self, to: Coord) -> Option<Dir> {
        let dx = (to.x as i32 - self.x as i32).signum();
        let dy = (to.y as i32 - self.y as i32).signum();
        match (dx, dy) {
            (0, 0) => None,
            (-1, -1) => Some(Dir::Northwest),
            (-1, 0) => Some(Dir::West),
            (-1, 1) => Some(Dir::Southwest),
            (0, -1) => Some(Dir::North),
            (0, 1) => Some(Dir::South),
            (1, -1) => Some(Dir::Northeast),
            (1, 0) => Some(Dir::East),
            _ => Some(Dir::Southeast),
        }
    }

    /// `FieldCoordinate::step`.
    #[inline]
    pub const fn step(self, d: Dir, distance: i8) -> Coord {
        Coord { x: self.x + d.dx() * distance, y: self.y + d.dy() * distance }
    }

    /// `FieldCoordinate::neighbours`: the 8 adjacent squares in the engine's order (north,
    /// then clockwise); some may be off the pitch.
    pub const fn neighbours(self) -> [Coord; 8] {
        [
            self.step(Dir::North, 1),
            self.step(Dir::Northeast, 1),
            self.step(Dir::East, 1),
            self.step(Dir::Southeast, 1),
            self.step(Dir::South, 1),
            self.step(Dir::Southwest, 1),
            self.step(Dir::West, 1),
            self.step(Dir::Northwest, 1),
        ]
    }
}

/// `ffb-model` `Direction`, in the engine's order. North is towards y = 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Dir {
    North = 0,
    Northeast,
    East,
    Southeast,
    South,
    Southwest,
    West,
    Northwest,
}

impl Dir {
    #[inline]
    pub const fn dx(self) -> i8 {
        match self {
            Dir::Northeast | Dir::East | Dir::Southeast => 1,
            Dir::Northwest | Dir::West | Dir::Southwest => -1,
            Dir::North | Dir::South => 0,
        }
    }

    #[inline]
    pub const fn dy(self) -> i8 {
        match self {
            Dir::North | Dir::Northeast | Dir::Northwest => -1,
            Dir::South | Dir::Southeast | Dir::Southwest => 1,
            Dir::East | Dir::West => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_and_box_squares_are_told_apart() {
        assert!(Coord::new(0, 0).is_on_pitch());
        assert!(Coord::new(25, 14).is_on_pitch());
        assert!(!Coord::new(26, 0).is_on_pitch());
        assert!(!Coord::new(0, 15).is_on_pitch());
        assert!(!Coord::new(RSV_HOME_X, 3).is_on_pitch());
        assert!(Coord::new(RSV_HOME_X, 3).is_box());
        assert!(Coord::new(MNG_AWAY_X, 0).is_box());
        assert!(!Coord::new(5, 5).is_box());
        assert!(Coord::NONE.is_none());
        assert!(!Coord::NONE.is_on_pitch());
        assert!(!Coord::NONE.is_box());
    }

    #[test]
    fn index_round_trips_every_pitch_square() {
        for i in 0..SQUARES {
            let c = Coord::from_index(i);
            assert!(c.is_on_pitch());
            assert_eq!(c.index(), i);
        }
    }

    #[test]
    fn transform_mirrors_the_pitch_and_swaps_the_boxes() {
        assert_eq!(Coord::new(0, 4).transform(), Coord::new(25, 4));
        assert_eq!(Coord::new(12, 7).transform(), Coord::new(13, 7));
        assert_eq!(Coord::new(KO_HOME_X, 2).transform(), Coord::new(KO_AWAY_X, 2));
        assert_eq!(Coord::new(BAN_AWAY_X, 1).transform(), Coord::new(BAN_HOME_X, 1));
        for i in 0..SQUARES {
            let c = Coord::from_index(i);
            assert_eq!(c.transform().transform(), c);
        }
    }

    #[test]
    fn distance_adjacency_and_direction_follow_the_engine() {
        let a = Coord::new(5, 5);
        assert_eq!(a.distance_in_steps(Coord::new(8, 6)), 3);
        assert!(a.is_adjacent(Coord::new(6, 6)));
        assert!(!a.is_adjacent(a));
        assert_eq!(a.direction_to(a), None);
        assert_eq!(a.direction_to(Coord::new(5, 0)), Some(Dir::North));
        assert_eq!(a.direction_to(Coord::new(9, 9)), Some(Dir::Southeast));
        assert_eq!(a.direction_to(Coord::new(0, 5)), Some(Dir::West));
        let n = a.neighbours();
        assert_eq!(n[0], Coord::new(5, 4));
        assert_eq!(n[2], Coord::new(6, 5));
        assert_eq!(n[7], Coord::new(4, 4));
        for (i, c) in n.iter().enumerate() {
            assert!(a.is_adjacent(*c), "neighbour {i}");
        }
    }
}
