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
//! The one player the fast core adds itself is a raised one (`StepApothecary`'s RIP arm,
//! `UtilServerInjury::raise_player`): he is appended to the raising team's list, so he takes the
//! team's next free slot, and the players he may be ([`Raise`]: one per Lineman-keyword roster
//! position, built by the engine's own `Player::from_position`) are known when the table is
//! made. So a table is a [`TableX`]: the players, the raise candidates of the match, and per
//! team and candidate the table with that candidate in his slot ([`TableX::build`] makes them
//! all at once, at most `(1 + 3) * (1 + 3)` tables for a match where both teams can raise). A
//! raise moves the position's reference to that table ([`Players::add`]); the reference stays
//! one pointer and the reads (`pos.players[slot]`) stay what they were: the table is the first
//! field of a `TableX`.
//!
//! In this crate's unit tests the table is held in the position itself, so a test can write a
//! player the way it always did (`pos.players[3].stats[..] = ..`); reads are the same code, and
//! a raise writes the candidate into the slot.

use crate::board::{Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::state::PlayerData;
use core::ops::Deref;

/// The players by slot.
pub type Table = [PlayerData; SLOTS];

/// The most raise positions a team's roster may have for its raise to be held
/// (`InjuryMechanic::raise_positions`; no roster of the matrix has more than two).
pub const RAISE_CANDIDATES: usize = 3;

/// What a raise adds, per team (index 0 home, 1 away: the raising team, the dead player's
/// opponent). Fixed for a table: the bridge builds it from the engine's game
/// (`convert::raise_of`); nothing in the fast core changes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Raise {
    /// The team's candidates are held: the team could raise when the table was made (Masters
    /// of Undeath, or a player of the match with `allowsRaisingLineman`), it has not raised
    /// yet, its raise positions are at most [`RAISE_CANDIDATES`], it has a free slot, and every
    /// candidate's keywords are keywords of the match. A raise of a team whose candidates are
    /// not held is unported.
    pub held: [bool; 2],
    /// The number of candidates (the raise positions in the engine's order), 0 to
    /// [`RAISE_CANDIDATES`]. 0 with `held`: the roster has no raise position (nothing is raised).
    pub n: [u8; 2],
    /// The raised player is MISSING (`RaiseType::THRALL`), not a RESERVE (ZOMBIE, ROTTER).
    pub missing: [bool; 2],
    /// The slot a raised player takes: the team's first slot after its players.
    pub slot: [Slot; 2],
    /// The candidates' `PlayerData`, in the order of `n`.
    pub cands: [[PlayerData; RAISE_CANDIDATES]; 2],
}

impl Raise {
    /// No team can raise.
    pub const NONE: Raise = Raise {
        held: [false; 2],
        n: [0; 2],
        missing: [false; 2],
        slot: [NO_SLOT; 2],
        cands: [[PlayerData::EMPTY; RAISE_CANDIDATES]; 2],
    };

    /// Whether the candidates are consistent: `n` within its bound, the slot of a held team its
    /// team's and within it.
    pub fn valid(&self) -> bool {
        let mut t = 0;
        while t < 2 {
            if self.n[t] as usize > RAISE_CANDIDATES {
                return false;
            }
            if self.held[t] {
                let s = self.slot[t] as usize;
                if s < t * TEAM_SLOTS || s >= (t + 1) * TEAM_SLOTS {
                    return false;
                }
            }
            t += 1;
        }
        true
    }
}

/// A tracked skill enhancement a player of the table holds: the effects a skill whose usage is
/// tracked outside the activation and removed at the end of the turn granted under its own
/// name (`Player::has_active_enhancement(skill name)`: Frenzied Rush's Frenzy, Slashing Nails'
/// Claws, Shot to Nothing's Hail Mary Pass, Incorporeal's property). The table holds the player
/// with them; `mark_skills_tracked_outside_of_activation_and_remove_effects` takes them away
/// ([`Players::ungrant`]: the table without them).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grant {
    pub slot: Slot,
    pub skill: crate::enums::SkillId,
}

/// The skills Wisdom of the White Dwarf may grant (`Constant::grant_able_skills`), in its order
/// (the order of their names). Mighty Blow is granted with the value 1, which is what a player
/// without the skill reads (`PlayerData::mighty_blow`).
pub const WISDOM_SKILLS: [crate::enums::SkillId; 4] = [
    crate::enums::SkillId::BreakTackle,
    crate::enums::SkillId::Dauntless,
    crate::enums::SkillId::MightyBlow,
    crate::enums::SkillId::SureFeet,
];

/// The source of the Wisdom grant (bb2025 `WisdomOfTheWhiteDwarf::enhancement_source_name`).
pub const WISDOM_SOURCE: &str = "Granted by Wisdom of the White Dwarf";

/// The skills whose enhancement is a tracked skill enhancement the fast core grants (the skill,
/// what it grants): Frenzied Rush Frenzy, Slashing Nails Claws, Shot to Nothing Hail Mary Pass
/// (`SkillId::enhancement_skills`), Incorporeal the property `ignoreTacklezonesWhenMoving`
/// (`apply_avoid_dodging`).
pub fn tracked_enhancement(p: &PlayerData, skill: crate::enums::SkillId) -> Option<PlayerData> {
    use crate::enums::SkillId;
    let mut d = *p;
    match skill {
        SkillId::FrenziedRush | SkillId::SlashingNails | SkillId::ShotToNothing => {
            let gained = match skill {
                SkillId::FrenziedRush => SkillId::Frenzy,
                SkillId::SlashingNails => SkillId::Claw,
                _ => SkillId::HailMaryPass,
            };
            let mut s = *p.skills();
            s.insert(gained);
            d.set_skills(s);
        }
        SkillId::Incorporeal => {
            let mut t = *p.temp_props();
            let q = crate::props::prop::IGNORE_TACKLEZONES_WHEN_MOVING;
            t.0[(q.0 >> 6) as usize] |= 1u64 << (q.0 & 63);
            d.set_temp_props(t);
        }
        _ => return None,
    }
    Some(d)
}

/// The tracked skills of [`tracked_enhancement`], in the order a player's is looked for.
pub const TRACKED: [crate::enums::SkillId; 4] = [
    crate::enums::SkillId::FrenziedRush,
    crate::enums::SkillId::SlashingNails,
    crate::enums::SkillId::ShotToNothing,
    crate::enums::SkillId::Incorporeal,
];

/// The player `p` with the Wisdom grant of `skill` (`add_prayer_skill(WISDOM_SOURCE, skill,
/// value)`): the skill, and the enhancement under the Wisdom source.
pub fn wisdom_enhancement(p: &PlayerData, skill: crate::enums::SkillId) -> PlayerData {
    let mut d = *p;
    let mut s = *p.skills();
    s.insert(skill);
    d.set_skills(s);
    d.wisdom_granted = true;
    d
}

/// The tables the grants of a table lead to (each with its grant, its `base` the root): per
/// slot the tracked skill enhancement of the player's tracked skill, per slot and Wisdom skill
/// the Wisdom grant (only for the players of a team with a player who can grant). Made from the
/// table alone ([`build_grants`]), so a table read back from bytes gets the same.
pub struct Grants {
    pub root: &'static TableX,
    pub tracked: [Option<&'static TableX>; SLOTS],
    pub wisdom: [[Option<&'static TableX>; 4]; SLOTS],
}

/// The [`Grants`] of a table with no grant, no Wisdom grant and no raised candidate; `None`
/// when it is not such a table or no grant can be made in it. Each table is stored by `keep`.
pub fn build_grants(root: &'static TableX, keep: &mut dyn FnMut(TableX) -> &'static TableX) -> Option<Grants> {
    use crate::props::prop;
    if root.grant.is_some() || root.wisdom.is_some() || root.cell != [0; 2] {
        return None;
    }
    let mut g = Grants { root, tracked: [None; SLOTS], wisdom: [[None; 4]; SLOTS] };
    let mut any = false;
    let mut grantor = [false; 2];
    let mut s = 0;
    while s < SLOTS {
        if root.t[s].has_prop(prop::CAN_GRANT_SKILLS_TO_TEAM_MATES) {
            grantor[s / TEAM_SLOTS] = true;
        }
        s += 1;
    }
    let granted = |slot: usize, d: PlayerData, gr: Grant, wisdom: bool, keep: &mut dyn FnMut(TableX) -> &'static TableX| {
        let mut x = TableX::plain(root.t);
        x.t[slot] = d;
        x.raise = root.raise;
        if wisdom {
            x.wisdom = Some(gr);
        } else {
            x.grant = Some(gr);
        }
        x.base = Some(root);
        keep(x)
    };
    s = 0;
    while s < SLOTS {
        let p = &root.t[s];
        let mut held = None;
        let mut n = 0;
        for k in TRACKED {
            if p.has_skill(k) {
                held = Some(k);
                n += 1;
            }
        }
        if let (Some(k), 1) = (held, n) {
            if let Some(d) = tracked_enhancement(p, k) {
                g.tracked[s] = Some(granted(s, d, Grant { slot: s as Slot, skill: k }, false, keep));
                any = true;
            }
        }
        if grantor[s / TEAM_SLOTS] && *p != PlayerData::EMPTY {
            let mut k = 0;
            while k < 4 {
                let skill = WISDOM_SKILLS[k];
                if !p.has_skill(skill) {
                    let d = wisdom_enhancement(p, skill);
                    g.wisdom[s][k] = Some(granted(s, d, Grant { slot: s as Slot, skill }, true, keep));
                    any = true;
                }
                k += 1;
            }
        }
        s += 1;
    }
    if any {
        Some(g)
    } else {
        None
    }
}

/// A players' table with the raise candidates of its match and the tables a raise leads to.
/// The table is the first field (`repr(C)`): a reference to a `TableX` reads its players with
/// no offset.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TableX {
    pub t: Table,
    pub raise: Raise,
    /// The candidate each team's raise slot holds: 0 none, else the candidate's index + 1.
    pub cell: [u8; 2],
    /// Per team and candidate: the table with the candidate added (`None`: the team raised
    /// already in this table, or holds no such candidate).
    next: [[Option<&'static TableX>; RAISE_CANDIDATES]; 2],
    /// The tracked skill enhancement a player of this table holds (at most one).
    pub grant: Option<Grant>,
    /// The Wisdom of the White Dwarf grant a player of this table holds: his slot and the
    /// granted skill (at most one; never with `grant`).
    pub wisdom: Option<Grant>,
    /// With `grant` or `wisdom`: the table without it (`None` in a table a raise led to: the
    /// removal is then unported).
    base: Option<&'static TableX>,
}

impl TableX {
    /// A table whose match raises nobody.
    pub const fn plain(t: Table) -> TableX {
        TableX { t, raise: Raise::NONE, cell: [0; 2], next: [[None; RAISE_CANDIDATES]; 2], grant: None, wisdom: None, base: None }
    }

    /// As [`TableX::build_granted`] for a table in which a player holds the Wisdom grant
    /// `wisdom`, as [`build_grants`] makes it: the raise candidates of `base`, and no table a
    /// raise leads to (a raise is then unported). `None`: a `base` that is not `t` with another
    /// player in the grant's slot, or that holds a grant or a raised candidate.
    pub fn build_wisdom(
        t: &Table,
        wisdom: Grant,
        base: &'static TableX,
        keep: &mut dyn FnMut(TableX) -> &'static TableX,
    ) -> Option<&'static TableX> {
        let s = wisdom.slot as usize;
        if s >= SLOTS || base.cell != [0; 2] || base.grant.is_some() || base.wisdom.is_some() {
            return None;
        }
        let mut i = 0;
        while i < SLOTS {
            if i != s && base.t[i] != t[i] {
                return None;
            }
            i += 1;
        }
        let mut x = TableX::plain(*t);
        x.raise = base.raise;
        x.wisdom = Some(wisdom);
        x.base = Some(base);
        Some(keep(x))
    }

    /// The table without the tracked skill enhancement, when it is known.
    #[inline]
    pub fn base(&self) -> Option<&'static TableX> {
        self.base
    }

    /// The table `t` of a match that raises `raise`, and every table a raise leads to, each
    /// stored by `keep` (which keeps it for the life of the process: the bridge leaks it; a
    /// fast-alone game would keep it in its own arena). `None`: `raise` is not valid.
    pub fn build(t: &Table, raise: &Raise, keep: &mut dyn FnMut(TableX) -> &'static TableX) -> Option<&'static TableX> {
        TableX::build_with(t, raise, None, keep)
    }

    /// As [`TableX::build`] for a table in which a player holds the tracked skill enhancement
    /// `grant`: every table of the family names it, and the table of the match (no raise yet)
    /// leads to `base`, the table without it. `None`: `raise` is not valid, or `base` is not
    /// `t` with another player in the grant's slot and the same raise candidates.
    pub fn build_granted(
        t: &Table,
        raise: &Raise,
        grant: Grant,
        base: &'static TableX,
        keep: &mut dyn FnMut(TableX) -> &'static TableX,
    ) -> Option<&'static TableX> {
        let s = grant.slot as usize;
        if s >= SLOTS || base.raise != *raise || base.cell != [0; 2] || base.grant.is_some() {
            return None;
        }
        let mut i = 0;
        while i < SLOTS {
            if i != s && base.t[i] != t[i] {
                return None;
            }
            i += 1;
        }
        TableX::build_with(t, raise, Some((grant, base)), keep)
    }

    fn build_with(
        t: &Table,
        raise: &Raise,
        grant: Option<(Grant, &'static TableX)>,
        keep: &mut dyn FnMut(TableX) -> &'static TableX,
    ) -> Option<&'static TableX> {
        if !raise.valid() {
            return None;
        }
        const C: usize = RAISE_CANDIDATES + 1;
        let n = [
            if raise.held[0] { raise.n[0] as usize } else { 0 },
            if raise.held[1] { raise.n[1] as usize } else { 0 },
        ];
        let mut made: [[Option<&'static TableX>; C]; C] = [[None; C]; C];
        // From the tables with both candidates in down to the table of the match: the tables a
        // raise leads to are made first.
        let mut h = n[0] + 1;
        while h > 0 {
            h -= 1;
            let mut a = n[1] + 1;
            while a > 0 {
                a -= 1;
                let mut x = TableX::plain(*t);
                x.raise = *raise;
                x.cell = [h as u8, a as u8];
                if let Some((g, base)) = grant {
                    x.grant = Some(g);
                    if h == 0 && a == 0 {
                        x.base = Some(base);
                    }
                }
                if h > 0 {
                    x.t[raise.slot[0] as usize] = raise.cands[0][h - 1];
                }
                if a > 0 {
                    x.t[raise.slot[1] as usize] = raise.cands[1][a - 1];
                }
                let mut c = 0;
                while c < RAISE_CANDIDATES {
                    if h == 0 && c < n[0] {
                        x.next[0][c] = made[c + 1][a];
                    }
                    if a == 0 && c < n[1] {
                        x.next[1][c] = made[h][c + 1];
                    }
                    c += 1;
                }
                made[h][a] = Some(keep(x));
            }
        }
        made[0][0]
    }

    /// The table with the candidate `choice` of `team` added, `None` when there is none.
    #[inline]
    pub fn after_raise(&self, team: usize, choice: usize) -> Option<&'static TableX> {
        if team < 2 && choice < RAISE_CANDIDATES {
            self.next[team][choice]
        } else {
            None
        }
    }
}

/// Every player with no stats and no skills, in a match that raises nobody.
pub static BLANK: TableX = TableX::plain([PlayerData::EMPTY; SLOTS]);

#[cfg(not(test))]
#[derive(Clone, Copy)]
pub struct Players(&'static TableX, Option<&'static Grants>);

#[cfg(not(test))]
impl Players {
    /// The players of a table that lives as long as the process.
    #[inline]
    pub const fn shared(table: &'static TableX) -> Players {
        Players(table, None)
    }

    /// The players of a table with the grants of its root ([`build_grants`] of the table, or
    /// of the table without its grant).
    #[inline]
    pub const fn with_grants(table: &'static TableX, grants: Option<&'static Grants>) -> Players {
        Players(table, grants)
    }

    /// The grants the position can make ([`Players::with_grants`]).
    #[inline]
    pub fn grants(&self) -> Option<&'static Grants> {
        self.1
    }

    /// The table of the slot's tracked skill enhancement is taken (`add_skill_enhancement`).
    /// `false`: the table is not the grants' root, or the slot has no such table (nothing
    /// changed).
    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        match self.1 {
            Some(g) if core::ptr::eq(self.0, g.root) && (slot as usize) < SLOTS => match g.tracked[slot as usize] {
                Some(t) => {
                    self.0 = t;
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// The table of the Wisdom grant of `WISDOM_SKILLS[k]` to the slot's player is taken.
    /// `false` as for [`Players::grant_tracked`].
    pub fn grant_wisdom(&mut self, slot: Slot, k: usize) -> bool {
        match self.1 {
            Some(g) if core::ptr::eq(self.0, g.root) && (slot as usize) < SLOTS && k < 4 => match g.wisdom[slot as usize][k] {
                Some(t) => {
                    self.0 = t;
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// The Wisdom grant a player holds.
    #[inline]
    pub fn wisdom(&self) -> Option<Grant> {
        self.0.wisdom
    }

    /// The Wisdom grant is taken away (`remove_enhancements(WISDOM_SOURCE)`): the table without
    /// it. `false`: there is none, or the table does not know the player without it.
    pub fn unwisdom(&mut self) -> bool {
        match (self.0.wisdom, self.0.base) {
            (Some(_), Some(b)) => {
                self.0 = b;
                true
            }
            _ => false,
        }
    }

    /// The player of the Wisdom grant's slot without it, when the table knows him.
    #[inline]
    pub fn wisdom_base_player(&self) -> Option<&PlayerData> {
        match (self.0.wisdom, self.0.base) {
            (Some(g), Some(b)) => Some(&b.t[g.slot as usize]),
            _ => None,
        }
    }

    /// The raise candidates of the match.
    #[inline]
    pub fn raise(&self) -> &Raise {
        &self.0.raise
    }

    /// The candidate each team's raise slot holds (`TableX::cell`).
    #[inline]
    pub fn cell(&self) -> [u8; 2] {
        self.0.cell
    }

    /// `team` raises its candidate `choice` into its raise slot. `false`: there is no such
    /// candidate, or the team raised already (nothing changed).
    pub fn add(&mut self, team: usize, choice: usize) -> bool {
        match self.0.after_raise(team, choice) {
            Some(next) => {
                self.0 = next;
                true
            }
            None => false,
        }
    }

    /// The tracked skill enhancement a player holds ([`Grant`]).
    #[inline]
    pub fn grant(&self) -> Option<Grant> {
        self.0.grant
    }

    /// The player of the grant's slot without the enhancement, when the table knows him.
    #[inline]
    pub fn base_player(&self) -> Option<&PlayerData> {
        match (self.0.grant, self.0.base) {
            (Some(g), Some(b)) => Some(&b.t[g.slot as usize]),
            _ => None,
        }
    }

    /// The enhancement is taken away (`remove_enhancements(skill name)`): the table without
    /// it. `false`: there is none, or the table does not know the player without it (nothing
    /// changed).
    pub fn ungrant(&mut self) -> bool {
        match (self.0.grant, self.0.base) {
            (Some(_), Some(b)) => {
                self.0 = b;
                true
            }
            _ => false,
        }
    }
}

#[cfg(not(test))]
impl Deref for Players {
    type Target = Table;

    #[inline]
    fn deref(&self) -> &Table {
        &self.0.t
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
pub struct Players {
    t: Table,
    raise: Raise,
    cell: [u8; 2],
    grant: Option<Grant>,
    wisdom: Option<Grant>,
    /// With `grant` or `wisdom`: the player of its slot without it.
    base: Option<PlayerData>,
    grants: Option<&'static Grants>,
}

#[cfg(test)]
impl Players {
    #[inline]
    pub const fn shared(table: &'static TableX) -> Players {
        Players::with_grants(table, None)
    }

    #[inline]
    pub const fn with_grants(table: &'static TableX, grants: Option<&'static Grants>) -> Players {
        let base = match (table.grant, table.wisdom, table.base) {
            (Some(g), _, Some(b)) | (None, Some(g), Some(b)) => Some(b.t[g.slot as usize]),
            _ => None,
        };
        Players { t: table.t, raise: table.raise, cell: table.cell, grant: table.grant, wisdom: table.wisdom, base, grants }
    }

    /// A test position's players as the shared table of their own: its grants made
    /// ([`build_grants`]) and kept for the test.
    pub fn with_own_grants(&self) -> Players {
        let keep = &mut |x: TableX| -> &'static TableX { std::boxed::Box::leak(std::boxed::Box::new(x)) };
        let mut x = TableX::plain(self.t);
        x.raise = self.raise;
        let root = keep(x);
        let g = build_grants(root, keep).map(|g| &*std::boxed::Box::leak(std::boxed::Box::new(g)));
        Players::with_grants(root, g)
    }

    pub fn grants(&self) -> Option<&'static Grants> {
        self.grants
    }

    /// As the shared table's: the granted table's content is taken (the test build has no
    /// pointer to compare, so it asks that no grant is held and no candidate raised).
    fn take(&mut self, t: Option<&'static TableX>) -> bool {
        match t {
            Some(t) if self.grant.is_none() && self.wisdom.is_none() && self.cell == [0; 2] => {
                let g = t.grant.or(t.wisdom).expect("a granted table");
                self.base = Some(self.t[g.slot as usize]);
                self.t = t.t;
                self.grant = t.grant;
                self.wisdom = t.wisdom;
                true
            }
            _ => false,
        }
    }

    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        let t = self.grants.and_then(|g| g.tracked.get(slot as usize).copied().flatten());
        self.take(t)
    }

    pub fn grant_wisdom(&mut self, slot: Slot, k: usize) -> bool {
        let t = self.grants.and_then(|g| g.wisdom.get(slot as usize).and_then(|w| w.get(k)).copied().flatten());
        self.take(t)
    }

    #[inline]
    pub fn wisdom(&self) -> Option<Grant> {
        self.wisdom
    }

    pub fn unwisdom(&mut self) -> bool {
        match (self.wisdom, self.base) {
            (Some(g), Some(b)) => {
                self.t[g.slot as usize] = b;
                self.wisdom = None;
                self.base = None;
                true
            }
            _ => false,
        }
    }

    #[inline]
    pub fn wisdom_base_player(&self) -> Option<&PlayerData> {
        if self.wisdom.is_some() {
            self.base.as_ref()
        } else {
            None
        }
    }

    /// A test's tracked skill enhancement: the slot's player as he is now holds it, `base` is
    /// the player without it.
    pub fn set_grant(&mut self, grant: Grant, base: PlayerData) {
        self.grant = Some(grant);
        self.base = Some(base);
    }

    #[inline]
    pub fn grant(&self) -> Option<Grant> {
        self.grant
    }

    #[inline]
    pub fn base_player(&self) -> Option<&PlayerData> {
        if self.grant.is_some() {
            self.base.as_ref()
        } else {
            None
        }
    }

    /// As the shared table's: the player without the enhancement is written into the slot.
    pub fn ungrant(&mut self) -> bool {
        match (self.grant, self.base) {
            (Some(g), Some(b)) => {
                self.t[g.slot as usize] = b;
                self.grant = None;
                self.base = None;
                true
            }
            _ => false,
        }
    }

    #[inline]
    pub fn raise(&self) -> &Raise {
        &self.raise
    }

    #[inline]
    pub fn cell(&self) -> [u8; 2] {
        self.cell
    }

    /// A test's raise candidates (the table's players stay as they are).
    pub fn set_raise(&mut self, raise: Raise) {
        assert!(raise.valid());
        self.raise = raise;
        self.cell = [0; 2];
    }

    /// As the shared table's: the candidate is written into the raise slot.
    pub fn add(&mut self, team: usize, choice: usize) -> bool {
        let r = &self.raise;
        if team >= 2 || !r.held[team] || choice >= r.n[team] as usize || self.cell[team] != 0 {
            return false;
        }
        self.t[r.slot[team] as usize] = r.cands[team][choice];
        self.cell[team] = choice as u8 + 1;
        true
    }
}

#[cfg(test)]
impl Deref for Players {
    type Target = Table;

    #[inline]
    fn deref(&self) -> &Table {
        &self.t
    }
}

#[cfg(test)]
impl core::ops::DerefMut for Players {
    #[inline]
    fn deref_mut(&mut self) -> &mut Table {
        &mut self.t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{stat, Position, SkillSet};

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

    fn cand(ma: i8) -> PlayerData {
        PlayerData::new([ma, 3, 3, 4, 8], SkillSet::EMPTY, crate::props::PropSet::EMPTY)
    }

    /// Home (index 0) raises into slot 12 from two candidates, away into slot 40 from one.
    fn raise() -> Raise {
        let mut r = Raise::NONE;
        r.held = [true, true];
        r.n = [2, 1];
        r.slot = [12, 40];
        r.cands[0][0] = cand(4);
        r.cands[0][1] = cand(5);
        r.cands[1][0] = cand(6);
        r
    }

    fn keep(x: TableX) -> &'static TableX {
        std::boxed::Box::leak(std::boxed::Box::new(x))
    }

    /// The tables a raise leads to: each with the chosen candidate in the team's raise slot and
    /// nothing else changed; a team raises once; the other team still can, and both orders
    /// reach a table with the same players.
    #[test]
    fn a_raise_leads_to_the_table_with_the_candidate_in_his_slot() {
        let mut base = [PlayerData::EMPTY; SLOTS];
        base[0] = cand(7);
        let root = TableX::build(&base, &raise(), &mut keep).unwrap();
        assert_eq!(root.t, base);
        assert_eq!(root.cell, [0, 0]);
        let home = root.after_raise(0, 1).unwrap();
        assert_eq!(home.cell, [2, 0]);
        assert_eq!(home.t[12], cand(5));
        assert_eq!((home.t[0], home.t[40]), (cand(7), PlayerData::EMPTY));
        assert!(home.after_raise(0, 0).is_none());
        let both = home.after_raise(1, 0).unwrap();
        assert_eq!((both.t[12], both.t[40]), (cand(5), cand(6)));
        assert!(both.after_raise(0, 0).is_none() && both.after_raise(1, 0).is_none());
        let other = root.after_raise(1, 0).unwrap().after_raise(0, 1).unwrap();
        assert_eq!(other.t, both.t);
        // No third home candidate, no second away one.
        assert!(root.after_raise(0, 2).is_none() && root.after_raise(1, 1).is_none());
        // A team whose candidates are not held raises nobody.
        let mut r = raise();
        r.held[1] = false;
        let root = TableX::build(&base, &r, &mut keep).unwrap();
        assert!(root.after_raise(1, 0).is_none() && root.after_raise(0, 0).is_some());
        // A slot outside the team is refused.
        let mut r = raise();
        r.slot[1] = 12;
        assert!(TableX::build(&base, &r, &mut keep).is_none());
    }

    /// A table with a tracked skill enhancement leads to the table without it (the one player
    /// differs), every table of its family names the grant, and only the table of the match
    /// (no raise yet) knows the base. A base that differs elsewhere is refused.
    #[test]
    fn a_granted_table_leads_to_the_table_without_the_enhancement() {
        use crate::enums::SkillId;
        let mut base_t = [PlayerData::EMPTY; SLOTS];
        base_t[3] = cand(6);
        let mut t = base_t;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Frenzy);
        t[3].set_skills(skills);
        let g = Grant { slot: 3, skill: SkillId::FrenziedRush };
        let base = TableX::build(&base_t, &raise(), &mut keep).unwrap();
        let root = TableX::build_granted(&t, &raise(), g, base, &mut keep).unwrap();
        assert_eq!((root.grant, root.t), (Some(g), t));
        assert!(core::ptr::eq(root.base().unwrap(), base));
        let raised = root.after_raise(0, 0).unwrap();
        assert_eq!((raised.grant, raised.base().is_none()), (Some(g), true));
        assert!(base.grant.is_none() && base.base().is_none());
        let mut other = base_t;
        other[4] = cand(5);
        let wrong = TableX::build(&other, &raise(), &mut keep).unwrap();
        assert!(TableX::build_granted(&t, &raise(), g, wrong, &mut keep).is_none());
        // The test build: the player without the enhancement is written back.
        let mut p = Players::shared(root);
        assert_eq!((p.grant(), p.base_player()), (Some(g), Some(&base_t[3])));
        assert!(p.ungrant());
        assert_eq!((p.grant(), p[3]), (None, base_t[3]));
        assert!(!p.ungrant());
    }

    /// The test build's players do what the shared table does.
    #[test]
    fn a_test_position_raises_into_its_own_table() {
        let mut p = Position::blank();
        p.players.set_raise(raise());
        assert!(!p.players.add(0, 2));
        assert!(p.players.add(0, 0));
        assert_eq!((p.players[12], p.players.cell()), (cand(4), [1, 0]));
        assert!(!p.players.add(0, 1));
        assert!(p.players.add(1, 0));
        assert_eq!(p.players[40], cand(6));
    }
}
