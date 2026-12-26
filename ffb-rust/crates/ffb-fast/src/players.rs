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
use crate::state::{PlayerData, SkillSet};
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
    /// What the pre-game reads of the table besides: the players a team may hire and each
    /// player's Intensive Training count ([`Hires`]). Not compared with the engine (derived, as
    /// the raise candidates are).
    pub hires: Hires,
    /// A bit per slot: the player has no temporary skill, temporary property, temporary stat
    /// modifier or enhancement, so his zap (`StepSpecialEffect`'s ZAP, `steps::special_effect::
    /// zapped`) is the frog of the position alone. Derived as `hires` is; [`Players::remade`]
    /// clears the bit of every slot whose player it changes.
    pub zap_plain: u64,
    /// The zapped players of the table (12-26): per entry the slot ([`NO_SLOT`]: free) and the
    /// player as he was before the zap (the engine's `ZappedPlayer::original_player`), which
    /// `StepEndTurn` puts back at the drive end ([`Players::unzapped`]). A zap makes a new table
    /// (`Players::remade`) and moves only its own position's reference there, so the entries
    /// are the game's: a fork copies the reference with the position and a sibling fork keeps
    /// its own. More zapped players at once than [`ZAP_HELD`] are unported.
    pub zap_slot: [Slot; ZAP_HELD],
    pub zap_orig: [PlayerData; ZAP_HELD],
    /// Per slot the temporaries of the table's player as [`temp`] codes (12-26, start lane),
    /// known only where the bit of [`Raise::zap_plain`] is clear and the code is not 0: a
    /// player with something temporary and the code 0 has temporaries the codes do not say.
    /// Only the BB2025 prayers give a player of the table something temporary that lasts (the
    /// overlay, the tracked skill enhancements and the Wisdom grants are apart), and nothing
    /// takes them away during a game, so the zap gives them to the frog ([`temp::apply`],
    /// `Game::add_zapped_player` keeps the temporaries) and the unzap puts the player of before
    /// back with them (`restore_original`). Derived as `hires` is.
    pub temps: [u16; SLOTS],
}

/// [`Raise::temps`] codes: a bit per prayer enhancement, and the skill Intensive Training gave
/// (`SkillId` + 1 in bits 8 to 15).
pub mod temp {
    use crate::enums::SkillId;
    use crate::state::{stat, PlayerData};
    /// Stiletto: Stab.
    pub const STAB: u16 = 1 << 0;
    /// Iron Man: AV + 1 (limits 3 to 11).
    pub const AV_UP: u16 = 1 << 1;
    /// Greasy Cleats: MA - 1 (limits 1 to 9).
    pub const MA_DOWN: u16 = 1 << 2;
    /// Knuckle Dusters: Mighty Blow without a value.
    pub const MIGHTY_BLOW: u16 = 1 << 3;
    /// Bad Habits: Loner "2".
    pub const LONER: u16 = 1 << 4;
    /// Blessed Statue of Nuffle, Blessing of Nuffle: Pro.
    pub const PRO: u16 = 1 << 5;
    /// The shift of the Intensive Training skill (`SkillId` + 1; 0 none).
    pub const TRAINED_SHIFT: u16 = 8;

    /// The Intensive Training skill of a code.
    pub const fn trained(code: u16) -> Option<SkillId> {
        let k = code >> TRAINED_SHIFT;
        if k == 0 || k as usize > SkillId::COUNT {
            None
        } else {
            Some(SkillId::ALL[k as usize - 1])
        }
    }

    /// `TemporaryStatIncrementer` / `Decrementer` with the bb2025 limit on a stat without
    /// modifiers: `stat_with_modifiers` of the one modifier.
    pub const fn limited(v: i8, delta: i8, min: i8, max: i8) -> i8 {
        let sum = if v + delta > max { max } else { v + delta };
        let floor = if v == 0 { 0 } else { min };
        if sum < floor {
            floor
        } else {
            sum
        }
    }

    /// The temporary skill `k` with its value (`SkillFactory::default_skill_value_in` for a
    /// trained one, Loner "2" for Bad Habits) on `p`. `false`: a skill whose value would stand
    /// next to one the player has, or one whose value a rule reads that the fast core does not
    /// hold for a temporary skill.
    fn gain(p: &mut PlayerData, k: SkillId, loner: i8) -> bool {
        if matches!(k, SkillId::DirtyPlayer | SkillId::Animosity | SkillId::Hatred | SkillId::WorkingInTandem) {
            return false;
        }
        let valued = matches!(k, SkillId::MightyBlow | SkillId::BloodLust | SkillId::Loner);
        if p.has_skill(k) {
            // A second instance of a skill without a value reads as the one.
            return !valued;
        }
        match k {
            SkillId::MightyBlow => p.mighty_blow = 1,
            SkillId::BloodLust => p.blood_lust = 2,
            SkillId::Loner => {
                if p.loner != 0 {
                    return false;
                }
                p.loner = loner;
            }
            _ => {}
        }
        let mut s = *p.skills();
        s.insert(k);
        p.set_skills(s);
        true
    }

    /// The player `p` (without temporaries) with the temporaries of `code`, as the engine's
    /// player reads with them. `None`: a code the fast core cannot give him (see `gain`).
    pub fn apply(p: &PlayerData, code: u16) -> Option<PlayerData> {
        let mut d = *p;
        if code & AV_UP != 0 {
            d.stats[stat::AV] = limited(d.stats[stat::AV], 1, 3, 11);
        }
        if code & MA_DOWN != 0 {
            d.stats[stat::MA] = limited(d.stats[stat::MA], -1, 1, 9);
        }
        let skills = [(STAB, SkillId::Stab, 0), (MIGHTY_BLOW, SkillId::MightyBlow, 0), (LONER, SkillId::Loner, 2), (PRO, SkillId::Pro, 0)];
        for (bit, k, loner) in skills {
            if code & bit != 0 && !gain(&mut d, k, loner) {
                return None;
            }
        }
        if code >> TRAINED_SHIFT != 0 {
            let k = trained(code)?;
            let loner = if k == SkillId::Loner { 4 } else { 0 };
            if !gain(&mut d, k, loner) {
                return None;
            }
        }
        if code & !(STAB | AV_UP | MA_DOWN | MIGHTY_BLOW | LONER | PRO | (0xFF << TRAINED_SHIFT)) != 0 {
            return None;
        }
        Some(d)
    }
}

/// The most zapped players a table holds at once. Only the wizard zaps (`StepWizard`, one spell
/// a wizard, `inducementWizardsMax` wizards a team: one by default), and the unzap comes at
/// every drive end, so two is one zap per team in a drive; a further zap is unported.
pub const ZAP_HELD: usize = 2;

/// The most hire candidates (star, staff and mercenary positions) a team's roster may have for
/// its hires to be held.
pub const HIRE_CANDIDATES: usize = 32;

/// [`Hires::trainable_slots`] of a player whose count is not known (a mercenary hired with an extra
/// skill): an Intensive Training drawing him is unported.
pub const TRAINABLE_UNKNOWN: u8 = u8::MAX;

/// [`Hires::kind`]: the kind of a hire candidate (`StepBuyInducements::add_star_players`,
/// `add_staff`, `add_mercenaries`).
pub mod hire {
    pub const STAR: u8 = 1;
    pub const STAFF: u8 = 2;
    pub const MERCENARY: u8 = 3;
}

/// The key of a player's name (FNV-1a, 32 bits): how a star or staff member of the same name
/// on the other team is found (`add_star_players`' and `add_staff`'s maps by name).
pub const fn name_key(s: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < s.len() {
        h ^= s[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

/// The key of a hire candidate's position id ([`name_key`] folded to 16 bits): how the command
/// names a candidate (`act::BUY_INDUCEMENTS`, two path squares).
pub const fn hire_key(s: &[u8]) -> u16 {
    let h = name_key(s);
    (h ^ (h >> 16)) as u16
}

/// The pre-game's view of a table: who a team may hire (bb2025 `StepBuyInducements`: the roster's
/// STAR, INFAMOUS_STAFF and mercenary positions, each player made by the engine's own
/// `Player::from_position`, a mercenary with his type and Loner), and each player's Intensive
/// Training count. The bridge fills the candidates while the game is in its start
/// (`TurnMode::StartGame`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hires {
    /// The team's candidates are held: the roster has at most [`HIRE_CANDIDATES`] of them, their
    /// keys and names are distinct per kind, and their costs fit.
    pub held: [bool; 2],
    pub n: [u8; 2],
    /// `hire::*`.
    pub kind: [[u8; HIRE_CANDIDATES]; 2],
    /// [`hire_key`] of the position id.
    pub key: [[u16; HIRE_CANDIDATES]; 2],
    /// [`name_key`] of the position name (the player's name for a star or a staff member).
    pub name: [[u32; HIRE_CANDIDATES]; 2],
    /// The position's cost in thousands; a mercenary's with `INDUCEMENT_MERCENARIES_EXTRA_COST`.
    pub cost: [[u16; HIRE_CANDIDATES]; 2],
    /// The candidate's Intensive Training count (as [`Hires::trainable_slots`]).
    pub trainable: [[u8; HIRE_CANDIDATES]; 2],
    pub data: [[PlayerData; HIRE_CANDIDATES]; 2],
    /// The candidate's player is held: his keywords are the match's (a new custom keyword would
    /// renumber them) and the conversion holds him. A hire of one that is not is unported.
    pub hireable: [[bool; HIRE_CANDIDATES]; 2],
    /// `INDUCEMENT_MERCENARIES_SKILL_COST` in thousands.
    pub merc_skill_cost: u16,
    /// The options `allowStarOnBothTeams`, `allowStaffOnBothTeams`.
    pub both: [bool; 2],
    /// Per slot the length of `IntensiveTrainingHandler::eligible_skills` (bb2025) for the player
    /// with his starting and extra skills, capped at 254; [`TRAINABLE_UNKNOWN`] not known.
    pub trainable_slots: [u8; SLOTS],
    /// Per slot: `hire::STAR` for a player of the type STAR, `hire::STAFF` for one of the type
    /// INFAMOUS_STAFF, 0 for any other (or none).
    pub kind_slots: [u8; SLOTS],
    /// Per slot with a `kind_slots` kind: [`name_key`] of the player's name.
    pub name_slots: [u32; SLOTS],
    /// The team's riotous rookies are held (`StepRiotousRookies`): its roster's rookie positions
    /// (`GameMechanic::riotous_rookies_position`'s candidates: quantity 12 or 16, no IRREGULAR,
    /// in the roster's order) are at most [`ROOKIE_CANDIDATES`] and their keywords the match's.
    /// Held with none for a team without a roster (no rookie is made).
    pub rookies_held: [bool; 2],
    pub rookie_n: [u8; 2],
    /// The rookie of each position as `riotous_player` makes him (the type RIOTOUS_ROOKIE,
    /// Loner), and his Intensive Training count.
    pub rookie: [[PlayerData; ROOKIE_CANDIDATES]; 2],
    pub rookie_trainable: [[u8; ROOKIE_CANDIDATES]; 2],
    /// A mercenary candidate's Intensive Training count with an extra skill (12-26): the skills
    /// he lacks whose addition lowers [`Hires::trainable`] by exactly one (`merc_drop`) or leaves
    /// it (`merc_keep`); any other extra skill gives [`TRAINABLE_UNKNOWN`]. Empty for a star or
    /// staff member.
    pub merc_drop: [[SkillSet; HIRE_CANDIDATES]; 2],
    pub merc_keep: [[SkillSet; HIRE_CANDIDATES]; 2],
}

/// The most rookie positions a team's roster may have for its riotous rookies to be held.
pub const ROOKIE_CANDIDATES: usize = 4;

impl Hires {
    pub const NONE: Hires = Hires {
        held: [false; 2],
        n: [0; 2],
        kind: [[0; HIRE_CANDIDATES]; 2],
        key: [[0; HIRE_CANDIDATES]; 2],
        name: [[0; HIRE_CANDIDATES]; 2],
        cost: [[0; HIRE_CANDIDATES]; 2],
        trainable: [[0; HIRE_CANDIDATES]; 2],
        data: [[PlayerData::EMPTY; HIRE_CANDIDATES]; 2],
        hireable: [[false; HIRE_CANDIDATES]; 2],
        merc_skill_cost: 0,
        both: [false; 2],
        trainable_slots: [0; SLOTS],
        kind_slots: [0; SLOTS],
        name_slots: [0; SLOTS],
        rookies_held: [false; 2],
        rookie_n: [0; 2],
        rookie: [[PlayerData::EMPTY; ROOKIE_CANDIDATES]; 2],
        rookie_trainable: [[0; ROOKIE_CANDIDATES]; 2],
        merc_drop: [[SkillSet::EMPTY; HIRE_CANDIDATES]; 2],
        merc_keep: [[SkillSet::EMPTY; HIRE_CANDIDATES]; 2],
    };

    /// The candidate of `team` of the kind and key, if held.
    pub fn find(&self, team: usize, kind: u8, key: u16) -> Option<usize> {
        if team >= 2 || !self.held[team] {
            return None;
        }
        let mut i = 0;
        while i < self.n[team] as usize && i < HIRE_CANDIDATES {
            if self.kind[team][i] == kind && self.key[team][i] == key {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}

impl Raise {
    /// No team can raise.
    pub const NONE: Raise = Raise {
        held: [false; 2],
        n: [0; 2],
        missing: [false; 2],
        slot: [NO_SLOT; 2],
        cands: [[PlayerData::EMPTY; RAISE_CANDIDATES]; 2],
        hires: Hires::NONE,
        zap_plain: 0,
        zap_slot: [NO_SLOT; ZAP_HELD],
        zap_orig: [PlayerData::EMPTY; ZAP_HELD],
        temps: [0; SLOTS],
    };

    /// The temporaries of the slot's player are known: none ([`Raise::zap_plain`]) or the
    /// [`Raise::temps`] code.
    #[inline]
    pub fn temps_known(&self, slot: Slot) -> bool {
        (slot as usize) < SLOTS && (self.zap_plain >> slot & 1 != 0 || self.temps[slot as usize] != 0)
    }

    /// `self` with the temporaries `code` added to the slot's player (a prayer's enhancement):
    /// recorded when his temporaries were known and the code holds them, else they stay not
    /// known (the code 0; [`Raise::changed`] clears the `zap_plain` bit of a changed player).
    pub fn with_temp(&self, slot: Slot, code: u16) -> Raise {
        let mut r = *self;
        let s = slot as usize;
        if s < SLOTS {
            let old = r.temps[s];
            let trained_twice = old >> temp::TRAINED_SHIFT != 0 && code >> temp::TRAINED_SHIFT != 0;
            r.temps[s] = if self.temps_known(slot) && !trained_twice { old | code } else { 0 };
            if code != 0 {
                // He has something temporary now, whether or not his data changed (Greasy
                // Cleats on MA 1).
                r.zap_plain &= !(1u64 << s);
            }
        }
        r
    }

    /// `self` with `orig` held as the player of `slot` before his zap. `None`: every entry is
    /// taken, or the slot is held already.
    pub fn with_zapped(&self, slot: Slot, orig: PlayerData) -> Option<Raise> {
        if self.zap_slot.contains(&slot) {
            return None;
        }
        let i = self.zap_slot.iter().position(|s| *s == NO_SLOT)?;
        let mut r = *self;
        r.zap_slot[i] = slot;
        r.zap_orig[i] = orig;
        Some(r)
    }

    /// The table with every held zapped player put back, and the raise without the entries,
    /// the slots put back marked [`Raise::zap_plain`] again when they hold nothing temporary
    /// (the original's temporaries are the frog's, [`Raise::temps`], unchanged since the zap:
    /// a table with a grant is never unzapped).
    pub fn unzap(&self, t: &Table) -> (Table, Raise) {
        let mut t = *t;
        let mut r = *self;
        let mut i = 0;
        while i < ZAP_HELD {
            let s = r.zap_slot[i];
            if (s as usize) < SLOTS {
                t[s as usize] = r.zap_orig[i];
                if r.temps[s as usize] == 0 {
                    r.zap_plain |= 1u64 << s;
                }
            }
            r.zap_slot[i] = NO_SLOT;
            r.zap_orig[i] = PlayerData::EMPTY;
            i += 1;
        }
        (t, r)
    }

    /// The bits (`Scalars::zapped` layout: a word per team) of the slots with a held zap entry.
    pub fn zap_bits(&self) -> [u32; 2] {
        let mut b = [0u32; 2];
        for s in self.zap_slot {
            if (s as usize) < SLOTS {
                b[s as usize / TEAM_SLOTS] |= 1 << (s as usize % TEAM_SLOTS);
            }
        }
        b
    }

    /// `self` with the [`Raise::zap_plain`] bit of every slot whose player differs between
    /// `old` and `new` cleared, and set for a slot that was empty in `old`.
    pub fn changed(&self, old: &Table, new: &Table) -> Raise {
        let mut r = *self;
        let mut s = 0;
        while s < SLOTS {
            if old[s] == PlayerData::EMPTY && new[s] != PlayerData::EMPTY {
                // A player added (a hire, a rookie: `buy_inducements::add_player`) is made from
                // his position with nothing temporary (12-26).
                r.zap_plain |= 1u64 << s;
                r.temps[s] = 0;
            } else if old[s] != new[s] {
                r.zap_plain &= !(1u64 << s);
            }
            s += 1;
        }
        r
    }

    /// Whether the candidates are consistent: `n` within its bound, the slot of a held team its
    /// team's and within it.
    pub fn valid(&self) -> bool {
        if self.zap_slot.iter().any(|s| *s != NO_SLOT && *s as usize >= SLOTS) {
            return false;
        }
        let mut t = 0;
        while t < 2 {
            if self.n[t] as usize > RAISE_CANDIDATES
                || self.hires.n[t] as usize > HIRE_CANDIDATES
                || self.hires.rookie_n[t] as usize > ROOKIE_CANDIDATES
            {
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

/// What makes the table of a match whose players changed in the pre-game (a prayer's
/// enhancement, a hired player): the players `t` with the raise candidates `raise`, kept for the
/// life of the process with every table a raise leads to and the grants of the table
/// (`TableX::build`, [`build_grants`]). Whoever builds the positions sets it once ([`set_remake`]:
/// the bridge keeps one table per distinct content); a fast-alone game would keep the tables in
/// its own arena. `None` from it: the table cannot be made (the change is then unported).
pub type Remake = fn(&Table, &Raise) -> Option<Players>;

static REMAKE: std::sync::OnceLock<Remake> = std::sync::OnceLock::new();

/// Sets the table maker of [`Players::remade`] (the first call wins).
pub fn set_remake(f: Remake) {
    let _ = REMAKE.set(f);
}

/// Whether a table maker is set.
pub fn remake_set() -> bool {
    REMAKE.get().is_some()
}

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

    /// Which table the position reads, for the state hash: the table's address. A table lives
    /// as long as the process and whoever makes tables keeps one per content
    /// ([`set_remake`], the bridge's and the standalone start's `shared_players`), so two
    /// positions read the same players exactly when they read the same table; a table the
    /// pre-game remade (a prayer's skill, a hire, a rookie) is another table.
    #[inline]
    pub fn identity(&self) -> u64 {
        self.0 as *const TableX as usize as u64
    }

    /// The raise candidates of the match.
    #[inline]
    pub fn raise(&self) -> &Raise {
        &self.0.raise
    }

    /// The players with `t` as the table of the match and `raise` as its raise candidates, made
    /// by the table maker ([`set_remake`]). Only for the table of the match itself (no grant, no
    /// Wisdom grant, nobody raised: a change in the pre-game). `None`: not such a table, no
    /// maker, or the maker could not make it (nothing changed).
    pub fn remade(&self, t: &Table, raise: &Raise) -> Option<Players> {
        if self.0.grant.is_some() || self.0.wisdom.is_some() || self.0.cell != [0; 2] {
            return None;
        }
        let f = REMAKE.get()?;
        f(t, &raise.changed(&self.0.t, t))
    }

    /// The players with every held zapped player put back ([`Raise::unzap`]), made by the table
    /// maker: the table the game had before its zaps, when nothing else changed. `None` as for
    /// [`Players::remade`].
    pub fn unzapped(&self) -> Option<Players> {
        if self.0.grant.is_some() || self.0.wisdom.is_some() || self.0.cell != [0; 2] {
            return None;
        }
        let (t, r) = self.0.raise.unzap(&self.0.t);
        let f = REMAKE.get()?;
        f(&t, &r)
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

    /// A test position owns its table (no address to tell tables apart): 0. The state hash
    /// then tells a test position's tables apart by the raise cell and the grants only.
    #[inline]
    pub fn identity(&self) -> u64 {
        0
    }

    /// As the shared table's: the test position's own table becomes `t` (no maker needed).
    pub fn remade(&self, t: &Table, raise: &Raise) -> Option<Players> {
        if self.grant.is_some() || self.wisdom.is_some() || self.cell != [0; 2] || !raise.valid() {
            return None;
        }
        let mut p = *self;
        p.raise = raise.changed(&self.t, t);
        p.t = *t;
        p.grants = None;
        Some(p)
    }

    /// As the shared table's.
    pub fn unzapped(&self) -> Option<Players> {
        if self.grant.is_some() || self.wisdom.is_some() || self.cell != [0; 2] {
            return None;
        }
        let (t, r) = self.raise.unzap(&self.t);
        let mut p = *self;
        p.raise = r;
        p.t = t;
        p.grants = None;
        Some(p)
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

    /// The prayers' enhancements as `temp::apply` gives them (engine tests of
    /// `prayer_player_effect.rs`: `greasy_cleats_reduces_movement_by_one`,
    /// `iron_man_increases_armour_by_one`, `stiletto_grants_stab_skill`,
    /// `bad_habits_grants_loner_with_2_value`, `knuckle_dusters_grants_mighty_blow`; the bb2025
    /// stat limits MA 1 to 9, AV 3 to 11), and `Raise::with_temp`: recorded for a player whose
    /// temporaries are known, not known else.
    #[test]
    fn the_temporaries_codes() {
        use crate::enums::SkillId;
        let p = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        let d = temp::apply(&p, temp::MA_DOWN | temp::AV_UP).unwrap();
        assert_eq!(d.stats, [5, 3, 3, 4, 9]);
        let d = temp::apply(&p, temp::STAB | temp::MIGHTY_BLOW | temp::LONER | temp::PRO).unwrap();
        assert!(d.has_skill(SkillId::Stab) && d.has_skill(SkillId::MightyBlow) && d.has_skill(SkillId::Pro));
        assert_eq!((d.loner, d.mighty_blow), (2, 1));
        let capped = PlayerData::new([1, 3, 3, 4, 11], SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        assert_eq!(temp::apply(&capped, temp::MA_DOWN | temp::AV_UP).unwrap().stats, [1, 3, 3, 4, 11]);
        // A trained skill with its default value; one a rule reads the value of: none.
        let d = temp::apply(&p, (SkillId::Loner as u16 + 1) << temp::TRAINED_SHIFT).unwrap();
        assert_eq!(d.loner, 4);
        assert!(temp::apply(&p, (SkillId::DirtyPlayer as u16 + 1) << temp::TRAINED_SHIFT).is_none());
        // Bad Habits next to a trained Loner: two values, none.
        assert!(temp::apply(&p, temp::LONER | (SkillId::Loner as u16 + 1) << temp::TRAINED_SHIFT).is_none());
        let mut r = Raise::NONE;
        r.zap_plain = 1 << 3;
        let r = r.with_temp(3, temp::STAB).with_temp(3, temp::PRO).with_temp(4, temp::STAB);
        assert_eq!((r.temps[3], r.temps[4], r.zap_plain), (temp::STAB | temp::PRO, 0, 0));
        assert!(r.temps_known(3) && !r.temps_known(4));
    }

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
