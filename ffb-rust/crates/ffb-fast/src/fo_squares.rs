//! The derived form of StepSecondMoveFuriousOutburst's move squares (12-26; the rule is in
//! `steps/furious_outburst.rs`, which re-exports this module). Apart from the steps because the
//! bridge's conversion reads it (`convert::furious_outburst_form`): the conversion cache key
//! covers this file, not the steps.
//!
//! One marker entry ([`marker`]: the acting player's square when the squares were added, dodge
//! [`FO_MARK`], rush 1 when only the end zone counted) stands for the squares
//! [`radius_squares`] gives from it, each with no dodge and no rush. [`expand`] gives the
//! engine's list back.

use crate::board::NO_SLOT;
use crate::geom::{Coord, FIELD_WIDTH};
use crate::state::{MoveSq, MoveSquares, Position};

/// The dodge value of the marker entry (a real minimum roll is at most 6).
pub const FO_MARK: u8 = 0xFF;
/// The most squares [`expand`] gives: the held ones and the 48 derived.
pub const MAX_EXPANDED: usize = MoveSquares::CAP + 48;

/// The marker entry of the derived squares around `o`.
pub const fn marker(o: Coord, endzone_only: bool) -> MoveSq {
    MoveSq { c: o, dodge: FO_MARK, gfi: endzone_only as u8 }
}

/// The squares StepSecondMoveFuriousOutburst adds for an acting player on `o`, in the engine's
/// order (dx, then dy, from -3): on the pitch, empty (or the acting player's own square), and,
/// with `endzone_only`, on the other team's end zone line (x 25 for the home team, x 0 for the
/// away team).
pub fn radius_squares(pos: &Position, o: Coord, endzone_only: bool, out: &mut [Coord; 48]) -> usize {
    let actor = pos.acting.slot;
    let endzone_x = if pos.g.home_playing { FIELD_WIDTH - 1 } else { 0 };
    let mut n = 0;
    for dx in -3i8..=3 {
        for dy in -3i8..=3 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let c = Coord::new(o.x + dx, o.y + dy);
            if !c.is_on_pitch() {
                continue;
            }
            let at = pos.board.player_at(c);
            if (at == NO_SLOT || (at == actor && actor != NO_SLOT)) && (!endzone_only || c.x == endzone_x) {
                out[n] = c;
                n += 1;
            }
        }
    }
    n
}

/// The move squares as the engine holds them: the held entries in order, a marker replaced by
/// its derived squares (a square already given is not given again). Their number.
pub fn expand(pos: &Position, out: &mut [MoveSq; MAX_EXPANDED]) -> usize {
    let mut n = 0;
    let mut push = |out: &mut [MoveSq; MAX_EXPANDED], m: MoveSq| {
        if n < MAX_EXPANDED && !out[..n].iter().any(|x| x.c == m.c) {
            out[n] = m;
            n += 1;
        }
    };
    for &m in pos.move_squares.as_slice() {
        if m.dodge == FO_MARK {
            let mut sq = [Coord::NONE; 48];
            let k = radius_squares(pos, m.c, m.gfi != 0, &mut sq);
            for &c in &sq[..k] {
                push(out, MoveSq { c, dodge: 0, gfi: 0 });
            }
        } else {
            push(out, m);
        }
    }
    n
}

/// The second move's insert of the squares around the acting player's square `o`: the entries
/// on those squares are taken out and the marker added (none when there is no square).
/// `false` (nothing changed): a marker is held already, or the entries do not fit.
pub fn insert_derived(pos: &mut Position, o: Coord, endzone_only: bool) -> bool {
    let mut sq = [Coord::NONE; 48];
    let k = radius_squares(pos, o, endzone_only, &mut sq);
    if k == 0 {
        return true;
    }
    const NO_SQ: MoveSq = MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 };
    let mut buf = [NO_SQ; MoveSquares::CAP];
    let mut n = 0;
    for &m in pos.move_squares.as_slice() {
        if m.dodge == FO_MARK {
            return false;
        }
        if !sq[..k].contains(&m.c) {
            buf[n] = m;
            n += 1;
        }
    }
    if n == MoveSquares::CAP {
        return false;
    }
    buf[n] = marker(o, endzone_only);
    pos.move_squares.replace(&buf[..n + 1]);
    true
}
