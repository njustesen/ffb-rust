//! The players of a match as a position refers to them (F15, fork cost).
//!
//! What the rules read of a player ([`PlayerData`]: stats, skills, properties, the per-player
//! values) does not change while the fast core plays: nothing outside the unit tests writes
//! it (the type holds the crate to that: outside the tests it gives no mutable access). So a position does not carry the 64
//! players; it refers to one table for the match, and a fork copies the reference. What does
//! change per player, the skills marked used, is `Position::used`.
//!
//! Whoever builds a position owns the table: the bridge keeps one per distinct content for the
//! life of the process. A change the fast core does not make itself (a skill or a stat that
//! changes in the engine) arrives as a new position with its own table.
//!
//! In this crate's unit tests the table is held in the position itself, so a test can write a
//! player the way it always did (`pos.players[3].stats[..] = ..`); reads are the same code.

use crate::board::SLOTS;
use crate::state::PlayerData;
use core::ops::Deref;

/// The players by slot.
pub type Table = [PlayerData; SLOTS];

/// Every player with no stats and no skills.
pub static BLANK: Table = [PlayerData::EMPTY; SLOTS];

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub struct Players(&'static Table);

#[cfg(not(test))]
impl Players {
    /// The players of a table that lives as long as the process.
    #[inline]
    pub const fn shared(table: &'static Table) -> Players {
        Players(table)
    }
}

#[cfg(not(test))]
impl Deref for Players {
    type Target = Table;

    #[inline]
    fn deref(&self) -> &Table {
        self.0
    }
}

impl Players {
    /// [`BLANK`].
    #[inline]
    pub fn blank() -> Players {
        Players::shared(&BLANK)
    }
}

#[cfg(test)]
#[derive(Clone, Copy)]
pub struct Players(Table);

#[cfg(test)]
impl Players {
    #[inline]
    pub const fn shared(table: &'static Table) -> Players {
        Players(*table)
    }
}

#[cfg(test)]
impl Deref for Players {
    type Target = Table;

    #[inline]
    fn deref(&self) -> &Table {
        &self.0
    }
}

#[cfg(test)]
impl core::ops::DerefMut for Players {
    #[inline]
    fn deref_mut(&mut self) -> &mut Table {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{stat, Position};

    #[test]
    fn a_test_writes_a_player_of_its_own_position_only() {
        let mut a = Position::blank();
        let b = a;
        a.players[3].stats[stat::MA] = 6;
        assert_eq!(a.players[3].stats[stat::MA], 6);
        assert_eq!(b.players[3].stats[stat::MA], 0);
        assert_eq!(Players::blank()[3], PlayerData::EMPTY);
        assert_eq!(a.players.len(), SLOTS);
    }
}
