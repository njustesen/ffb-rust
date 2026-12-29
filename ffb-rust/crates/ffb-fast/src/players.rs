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
/// (`InjuryMechanic::raise_positions`, the roster's Lineman-keyword positions that are not
/// stars, irregulars or staff). (m37 r12) The most any bb2025 roster has: renegades, 5
/// (`data25::ROSTERS`; a hired star is no position of the roster). Asserted against the data
/// in `ffb-fast-start` (`the_raise_candidates_hold_every_roster`) and against the engine's
/// rosters in the bridge.
pub const RAISE_CANDIDATES: usize = 5;

/// What a raise adds, per team (index 0 home, 1 away: the raising team, the dead player's
/// opponent). Fixed for a table: the bridge builds it from the engine's game
/// (`convert::raise_of`); nothing in the fast core changes it.
///
/// (m37 r18, the strict split step 3a) `repr(C)` with the candidates first: in a [`TableX`]
/// they follow the table at once, so a position's form index reads them as it reads the
/// table's players ([`Players`]).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Raise {
    /// The candidates' `PlayerData`, in the order of `n`.
    pub cands: [[PlayerData; RAISE_CANDIDATES]; 2],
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
    /// What the pre-game reads of the table besides: the players a team may hire and each
    /// player's Intensive Training count ([`Hires`]). Not compared with the engine (derived, as
    /// the raise candidates are).
    pub hires: Hires,
    /// A bit per slot: the player has no temporary skill, temporary property, temporary stat
    /// modifier or enhancement, so his zap (`StepSpecialEffect`'s ZAP, `steps::special_effect::
    /// zapped`) is the frog of the position alone. Derived as `hires` is; [`Players::remade`]
    /// clears the bit of every slot whose player it changes. (m37 r14) For a frog with a zap
    /// entry the bit says his temporaries are known, [`Raise::temps`] (his original's, which the
    /// frog keeps), whatever the code: the zap sets it (`Players::remade_plain`), the conversion
    /// sets it for a zapped player whose temporaries it reads.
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
    /// (m37 r14) Per slot the order of the free jump skills as the engine lists them
    /// ([`jump`] code; 0: the order [`Players::skill_before`] computes, [`JUMP_ORDER`] with a
    /// trained skill last). Set by the conversion where the engine's list differs, by the zap
    /// (the frog's [`jump::FROG`]) and put back by the unzap ([`Raise::zap_jump`]).
    pub jump: [u8; SLOTS],
    /// (m37 r14) Per zap entry the [`Raise::jump`] code of the original.
    pub zap_jump: [u8; ZAP_HELD],
}

/// (m37 r14) [`Raise::jump`] codes: 2 bits per free jump skill (Pogo, Leap, Very Long Legs in
/// that field order), 0 absent, else its place in the engine's list + 1.
pub mod jump {
    use crate::enums::SkillId;
    const SKILLS: [SkillId; 3] = [SkillId::Pogo, SkillId::Leap, SkillId::VeryLongLegs];

    /// The field of a skill; `None` for another skill.
    pub const fn field(k: SkillId) -> Option<u8> {
        match k {
            SkillId::Pogo => Some(0),
            SkillId::Leap => Some(1),
            SkillId::VeryLongLegs => Some(2),
            _ => None,
        }
    }

    /// The place of `k` in the code (1-based); `None`: absent or another skill.
    pub const fn place(code: u8, k: SkillId) -> Option<u8> {
        match field(k) {
            Some(f) => {
                let v = code >> (2 * f) & 3;
                if v == 0 {
                    None
                } else {
                    Some(v)
                }
            }
            None => None,
        }
    }

    /// `code` with `k` appended after the skills it holds (unchanged when it holds `k`).
    pub const fn append(code: u8, k: SkillId) -> u8 {
        let Some(f) = field(k) else { return code };
        if code >> (2 * f) & 3 != 0 {
            return code;
        }
        let mut n = 0u8;
        let mut i = 0;
        while i < 3 {
            if code >> (2 * i) & 3 != 0 {
                n += 1;
            }
            i += 1;
        }
        code | (n + 1) << (2 * f)
    }

    /// The code of a skill list in the engine's order (repeats count once).
    pub fn of_list(list: impl Iterator<Item = SkillId>) -> u8 {
        let mut code = 0u8;
        for k in list {
            code = append(code, k);
        }
        code
    }

    /// The code of [`super::JUMP_ORDER`] for the skills of `code` (the order the rule computes
    /// without a trained skill).
    pub fn canonical(code: u8) -> u8 {
        of_list(SKILLS.iter().copied().filter(|k| place(code, *k).is_some()))
    }

    /// The frog's (`ZappedPosition`'s skills): Very Long Legs, then Leap.
    pub const FROG: u8 = append(append(0, SkillId::VeryLongLegs), SkillId::Leap);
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
        // (m37 round 10) Animosity, Hatred and Working in Tandem are held with their "0" (as
        // `prayer::learn` gives them); a second instance of one would add a value.
        // (m37 r14) Dirty Player is held as `prayer::learn` holds it: its value is never read in
        // bb2025 (a static +1 on armour and on injury), so a trained one is the skill alone.
        let valued = matches!(
            k,
            SkillId::MightyBlow | SkillId::BloodLust | SkillId::Loner | SkillId::Animosity | SkillId::Hatred | SkillId::WorkingInTandem
        );
        if p.has_skill(k) {
            // A second instance of a skill without a value reads as the one.
            return !valued;
        }
        match k {
            SkillId::Animosity => p.animosity_all = true,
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

/// The most zap entries a table holds at once (m37 round 9, the bound proved): only the wizard
/// zaps (`StepWizard`'s ZAP; no bb2025 skill, star or prayer zaps), each cast spends one use of
/// the team's "wizard" (`use_one_of`), a use is never given back (`StateMechanic::
/// reset_inducements` resets the CONDITIONAL_REROLL inducement only), and a team has at most
/// `inducementWizardsMax` wizards, 1 by default. So a game holds at most one zap per wizard
/// bought, whatever the drives; a zap on a player zapped already (the other team's wizard on a
/// frog) is a second entry for his slot, as the engine's list keeps it. (m37 round 10) The
/// option has no maximum (`GameOptionInt`, default 1): the table holds 8 entries, so both teams'
/// wizards together up to 8 (4 a team with the option at 4); more is refused (an option gate):
/// at the purchase (`buy_inducements::add_to_set`) and at entry (`entry::zaps_possible`).
pub const ZAP_HELD: usize = 8;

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
    /// (m37 round 10) Per slot `skill_categories_normal` (bit = `SkillCategory` discriminant),
    /// [`CATEGORIES_UNKNOWN`] not known: with the count maker ([`set_trainable_count`]) the
    /// Intensive Training count is made from the player as he is ([`trainable_count`]).
    pub categories_slots: [u16; SLOTS],
    /// The candidates' and the rookies' (as `categories_slots`).
    pub categories: [[u16; HIRE_CANDIDATES]; 2],
    pub rookie_categories: [[u16; ROOKIE_CANDIDATES]; 2],
}

/// [`Hires::categories_slots`] of a player whose normal categories are not known.
pub const CATEGORIES_UNKNOWN: u16 = u16::MAX;

/// The Intensive Training count of a player with the skills and the normal categories
/// (`IntensiveTrainingHandler::eligible_skills`' length, capped at 254), made by the start's
/// skill table (`ffb_fast_start::game_start::trainable_count`).
pub type TrainableCount = fn(&SkillSet, u16) -> u8;

static TRAINABLE_COUNT: std::sync::OnceLock<TrainableCount> = std::sync::OnceLock::new();

/// Sets the count maker (once; a second call changes nothing).
pub fn set_trainable_count(f: TrainableCount) {
    let _ = TRAINABLE_COUNT.set(f);
}

/// The Intensive Training count of the slot's player as he is now (his temporary skills
/// included, as `eligible_skills` reads `has_skill` and `has_skill_property_in`). `None`: his
/// categories are not known, no count maker, or he has a temporary property (which the
/// conflicts read and the skill table does not).
pub fn trainable_count(players: &Players, slot: Slot) -> Option<u8> {
    trainable_count_with(players, slot, None)
}

/// (m37 r14) [`trainable_count`] with the skill `extra` added to the player's (a skill the
/// overlay gives him: the Hatred gained by Getting Even). A frog is counted as he is: the zap
/// leaves the original's `skill_categories_normal` (`Game::add_zapped_player` changes the
/// stats, the skills and the keywords only), which `eligible_skills` reads.
pub fn trainable_count_with(players: &Players, slot: Slot, extra: Option<crate::enums::SkillId>) -> Option<u8> {
    let s = slot as usize;
    if s >= SLOTS {
        return None;
    }
    let r = players.raise();
    let cats = r.hires.categories_slots[s];
    let p = &players[s];
    if cats == CATEGORIES_UNKNOWN || *p.temp_props() != crate::props::PropSet::EMPTY {
        return None;
    }
    let mut skills = *p.skills();
    if let Some(k) = extra {
        skills.insert(k);
    }
    Some(TRAINABLE_COUNT.get()?(&skills, cats))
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
        categories_slots: [CATEGORIES_UNKNOWN; SLOTS],
        categories: [[CATEGORIES_UNKNOWN; HIRE_CANDIDATES]; 2],
        rookie_categories: [[CATEGORIES_UNKNOWN; ROOKIE_CANDIDATES]; 2],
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
        jump: [0; SLOTS],
        zap_jump: [0; ZAP_HELD],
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

    /// (m37 r14) `self` with the skill `k` learned by the slot's player `p` (his data before):
    /// a free jump skill goes after the ones he lists (`Player::all_skill_ids`: a temporary
    /// skill last). The code is kept only where it differs from the rule's order.
    pub fn with_learned(&self, slot: Slot, p: &PlayerData, k: crate::enums::SkillId) -> Raise {
        let mut r = *self;
        let s = slot as usize;
        if s >= SLOTS || jump::field(k).is_none() {
            return r;
        }
        let before = if r.jump[s] != 0 {
            r.jump[s]
        } else {
            jump::of_list(JUMP_ORDER.iter().copied().filter(|x| p.has_skill(*x)))
        };
        let after = jump::append(before, k);
        r.jump[s] = if after == jump::canonical(after) { 0 } else { after };
        r
    }

    /// `self` with `orig` held as the player of `slot` before his zap, in the next free entry
    /// (`Game::add_zapped_player` pushes to the list). A slot held already (a frog zapped again)
    /// takes a second entry with the frog as its original: the unzap puts the entries back in
    /// order, so the frog's comes last and stays (`Game::unzap_all_players`). `None`: every entry
    /// is taken (refused at entry, [`ZAP_HELD`]).
    pub fn with_zapped(&self, slot: Slot, orig: PlayerData) -> Option<Raise> {
        let i = self.zap_slot.iter().position(|s| *s == NO_SLOT)?;
        let mut r = *self;
        r.zap_slot[i] = slot;
        r.zap_orig[i] = orig;
        // (m37 r14) The original's jump order goes with his entry; the frog lists Very Long
        // Legs, then Leap.
        if (slot as usize) < SLOTS {
            r.zap_jump[i] = r.jump[slot as usize];
            r.jump[slot as usize] = jump::FROG;
        }
        Some(r)
    }

    /// The table with every held zapped player put back, and the raise without the entries,
    /// the slots put back marked [`Raise::zap_plain`] again when they hold nothing temporary
    /// (the original's temporaries are the frog's, [`Raise::temps`], unchanged since the zap:
    /// a table with a grant is never unzapped).
    ///
    /// (m37 round 9) Per slot only its first entry is put back: the engine's drive end calls
    /// `Game::unzap_player` once per player, which takes the first list entry of his id; a frog
    /// zapped again keeps his second entry (the frog as original) and stays zapped, with his own
    /// player back, until the next drive end puts the frog back. The entries kept move to the
    /// front in their order.
    pub fn unzap(&self, t: &Table) -> (Table, Raise) {
        let mut t = *t;
        let mut r = *self;
        let mut kept = 0;
        let mut done = 0u64;
        let mut i = 0;
        while i < ZAP_HELD {
            let s = self.zap_slot[i];
            let o = self.zap_orig[i];
            let j = self.zap_jump[i];
            r.zap_slot[i] = NO_SLOT;
            r.zap_orig[i] = PlayerData::EMPTY;
            r.zap_jump[i] = 0;
            if (s as usize) < SLOTS {
                if done >> s & 1 == 0 {
                    done |= 1u64 << s;
                    t[s as usize] = o;
                    r.jump[s as usize] = j;
                    if r.temps[s as usize] == 0 {
                        r.zap_plain |= 1u64 << s;
                    } else {
                        // (m37 r14) The frog's bit (known temporaries) does not stay on the
                        // player put back: his code says them.
                        r.zap_plain &= !(1u64 << s);
                    }
                } else {
                    r.zap_slot[kept] = s;
                    r.zap_orig[kept] = o;
                    r.zap_jump[kept] = j;
                    kept += 1;
                }
            }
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
                r.jump[s] = 0;
            } else if old[s] != new[s] {
                r.zap_plain &= !(1u64 << s);
            }
            s += 1;
        }
        r
    }

    /// (m37 round 10) `self` for a table remade from one in which the teams of `cell` raised
    /// their candidate: the table the raised player is now part of holds nothing more to raise
    /// for those teams, as `convert::raise_of` makes the raise of a game whose team raised
    /// (`Scalars::raised`: no candidates, not held).
    pub fn raised_away(&self, cell: [u8; 2]) -> Raise {
        let mut r = *self;
        let mut t = 0;
        while t < 2 {
            if cell[t] != 0 {
                r.held[t] = false;
                r.n[t] = 0;
                r.missing[t] = false;
                r.slot[t] = NO_SLOT;
                r.cands[t] = [PlayerData::EMPTY; RAISE_CANDIDATES];
            }
            t += 1;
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
/// (`apply_avoid_dodging`), (m37 r17) Excuse Me, Are You a Zoat? Hypnotic Gaze (once a game:
/// tracked outside the activation, removed at its end like the others).
pub fn tracked_enhancement(p: &PlayerData, skill: crate::enums::SkillId) -> Option<PlayerData> {
    use crate::enums::SkillId;
    let mut d = *p;
    match skill {
        SkillId::FrenziedRush | SkillId::SlashingNails | SkillId::ShotToNothing | SkillId::ExcuseMeAreYouAZoat => {
            let gained = match skill {
                SkillId::FrenziedRush => SkillId::Frenzy,
                SkillId::SlashingNails => SkillId::Claw,
                // (m37 r17) `SkillId::enhancement_skills` (edition-blind in the engine): a
                // Zoat's skill used at StepSelectBlitzTarget grants Hypnotic Gaze.
                SkillId::ExcuseMeAreYouAZoat => SkillId::HypnoticGaze,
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
pub const TRACKED: [crate::enums::SkillId; 5] = [
    crate::enums::SkillId::FrenziedRush,
    crate::enums::SkillId::SlashingNails,
    crate::enums::SkillId::ShotToNothing,
    crate::enums::SkillId::Incorporeal,
    crate::enums::SkillId::ExcuseMeAreYouAZoat,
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

/// (m37 r18) [`wisdom_enhancement`] undone: the skill and the Wisdom mark taken away (the grant
/// is made only to a player without the skill, so this is the player it was made to).
pub fn without_wisdom(p: &PlayerData, skill: crate::enums::SkillId) -> PlayerData {
    let mut d = *p;
    let mut s = *p.skills();
    s.remove(skill);
    d.set_skills(s);
    d.wisdom_granted = false;
    d
}

/// The one tracked skill of [`TRACKED`] the player holds; `None` with none or several.
fn only_tracked(p: &PlayerData) -> Option<crate::enums::SkillId> {
    let mut held = None;
    let mut n = 0;
    for k in TRACKED {
        if p.has_skill(k) {
            held = Some(k);
            n += 1;
        }
    }
    if n == 1 {
        held
    } else {
        None
    }
}

/// A change of the players the fast core makes itself, each to a table that is kept once per
/// content ([`derive`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// The slot's player takes the tracked skill enhancement of his one tracked skill
    /// (`add_skill_enhancement`).
    Tracked(Slot),
    /// The slot's player takes the Wisdom grant of `WISDOM_SKILLS[k]`.
    Wisdom(Slot, u8),
    /// (m37 round 11) A Wisdom grant made before is taken again in a remade table (a zap, a
    /// raise, an unzap): as `Wisdom`, but no granter is asked for (the engine's enhancement
    /// stays on its player whatever happens to the granter, a zapped one included).
    WisdomKept(Slot, u8),
}

/// The table `from` with `change` made, stored by `keep` (which keeps one table per content:
/// [`TableX::same`], so every way to the same players ends at the same table). Works from any
/// table: the table of the match, one a raise led to, one with a grant. The new table keeps
/// `from`'s raise candidates and cell; a grant's table leads back to `from` (`base`); a raise in
/// a table with a grant leads back to the table without the grant with the same raise (made
/// the same way), so the grant can still be taken away after it. `None`: the change cannot be
/// made in `from` (a second grant, no such tracked skill or candidate, the team raised already,
/// a raise into the granted player's slot) — nothing is kept then, and the change is unported.
pub fn derive(from: &'static TableX, change: Change, keep: &mut dyn FnMut(TableX) -> &'static TableX) -> Option<&'static TableX> {
    let mut x = TableX::plain(from.t);
    x.raise = from.raise;
    match change {
        Change::Tracked(slot) => {
            let s = slot as usize;
            if s >= SLOTS || from.grant.is_some() {
                return None;
            }
            let k = only_tracked(&from.t[s])?;
            x.t[s] = tracked_enhancement(&from.t[s], k)?;
            x.grant = Some(Grant { slot, skill: k });
            x.base = Some(from);
            // (m37 r18) Next to a Wisdom grant: the table without the Wisdom grant is the one
            // without it with this grant made (the same table either order reaches).
            x.wisdom = from.wisdom;
            if from.wisdom.is_some() {
                x.wbase = Some(derive(from.wbase?, change, keep)?);
            }
        }
        Change::Wisdom(slot, k) | Change::WisdomKept(slot, k) => {
            let (s, k) = (slot as usize, k as usize);
            if s >= SLOTS || k >= 4 || from.wisdom.is_some() {
                return None;
            }
            let p = &from.t[s];
            let team = s / TEAM_SLOTS;
            let grantor = matches!(change, Change::WisdomKept(..))
                || (team * TEAM_SLOTS..(team + 1) * TEAM_SLOTS)
                    .any(|i| from.t[i].has_prop(crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES));
            if !grantor || *p == PlayerData::EMPTY || p.has_skill(WISDOM_SKILLS[k]) {
                return None;
            }
            x.t[s] = wisdom_enhancement(p, WISDOM_SKILLS[k]);
            x.wisdom = Some(Grant { slot, skill: WISDOM_SKILLS[k] });
            x.wbase = Some(from);
            // (m37 r18) Next to a tracked grant: the table without it is the one without it
            // with this Wisdom grant kept (no granter asked again: it was asked here).
            x.grant = from.grant;
            if from.grant.is_some() {
                x.base = Some(derive(from.base?, Change::WisdomKept(slot, k as u8), keep)?);
            }
        }
    }
    Some(keep(x))
}

/// What stores the tables the fast core derives itself ([`derive`] from a table that has no
/// prepared one: a grant in a table a raise led to, a raise in a table with a grant). It keeps
/// one table per content ([`TableX::same`]) for the life of the process; whoever builds the
/// positions sets it once ([`set_keep`]), with the table maker, and stores its own tables
/// through it too, so a derived table is the one any other way to the same players made.
pub type Keep = fn(TableX) -> &'static TableX;

static KEEP: std::sync::OnceLock<Keep> = std::sync::OnceLock::new();

/// Sets the store of [`derive`]d tables (the first call wins).
pub fn set_keep(f: Keep) {
    let _ = KEEP.set(f);
}

/// `from` with `change` made, stored by the store [`set_keep`] set; `None` without one.
#[cfg(not(test))]
fn derived(from: &'static TableX, change: Change) -> Option<&'static TableX> {
    let k = *KEEP.get()?;
    derive(from, change, &mut |x| k(x))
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
    if root.grant.is_some() || root.wisdom.is_some() {
        return None;
    }
    let mut g = Grants { root, tracked: [None; SLOTS], wisdom: [[None; 4]; SLOTS] };
    let mut any = false;
    let mut s = 0;
    while s < SLOTS {
        // The tables `derive` makes from the root, prepared (a pointer to follow in play).
        g.tracked[s] = derive(root, Change::Tracked(s as Slot), keep);
        any |= g.tracked[s].is_some();
        let mut k = 0;
        while k < 4 {
            g.wisdom[s][k] = derive(root, Change::Wisdom(s as Slot, k as u8), keep);
            any |= g.wisdom[s][k].is_some();
            k += 1;
        }
        s += 1;
    }
    if any {
        Some(g)
    } else {
        None
    }
}

/// Two optional table references to the same table (by address) or both none.
#[inline]
fn same_ref(a: Option<&'static TableX>, b: Option<&'static TableX>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => core::ptr::eq(a, b),
        _ => false,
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
    /// The grant list (m37 r18): one entry per source, in a fixed order — the tracked skill
    /// enhancement a player of this table holds (`grant`, at most one: it ends with its
    /// activation), then the Wisdom of the White Dwarf grant (`wisdom`, at most one: it ends with
    /// the turn). Both may be held at once, by two players or by one. Each entry's enhancement
    /// is applied to its player in `t` (the table is what the position reads); taking an entry
    /// away is the table with the entry cleared (`base`, `wbase`).
    pub grant: Option<Grant>,
    pub wisdom: Option<Grant>,
    /// With `grant`: the table without it, `wisdom` still held (`None` when it is not known: the
    /// removal is then unported).
    base: Option<&'static TableX>,
    /// With `wisdom`: the table without it, `grant` still held.
    wbase: Option<&'static TableX>,
}

/// (m37 r18, the strict split step 3a) The forms a position's slot can read, by index: the
/// table's players (`0..SLOTS`, the slot's own: [`IDENT`]), then each team's raise candidates
/// (`CAND_FORM + team * RAISE_CANDIDATES + choice`). They lie one after the other in a
/// [`TableX`] (`t`, then `raise.cands`), which the read relies on.
pub const CAND_FORM: usize = SLOTS;
/// The number of forms a [`TableX`] holds.
pub const FORMS: usize = CAND_FORM + 2 * RAISE_CANDIDATES;

/// Every slot reads its own player of the table.
pub const IDENT: [u8; SLOTS] = {
    let mut a = [0u8; SLOTS];
    let mut i = 0;
    while i < SLOTS {
        a[i] = i as u8;
        i += 1;
    }
    a
};

// The forms lie one after the other from the table's start ([`Players`]' read).
const _: () = assert!(
    core::mem::offset_of!(TableX, t) == 0
        && core::mem::offset_of!(TableX, raise) == core::mem::size_of::<Table>()
        && core::mem::offset_of!(Raise, cands) == 0
        && core::mem::size_of::<[[PlayerData; RAISE_CANDIDATES]; 2]>()
            == 2 * RAISE_CANDIDATES * core::mem::size_of::<PlayerData>()
        && FORMS <= 256
);

/// Whether `f` names a form of a table ([`FORMS`]). Every writer of a position's form byte
/// checks it ([`Players`]' setter), and so must any path that takes form bytes from outside.
#[inline]
pub const fn valid_form(f: usize) -> bool {
    f < FORMS
}

/// The table's form `f` ([`CAND_FORM`]): the one read of a form, for [`Players`]' `Index`.
/// A form out of range reads the table's first player (never reached: every writer checks
/// [`valid_form`]), so the read never leaves the table.
#[inline]
#[cfg_attr(test, allow(dead_code))]
fn form_at(x: &TableX, f: usize) -> &PlayerData {
    debug_assert!(valid_form(f), "a form out of range");
    let f = if valid_form(f) { f } else { 0 };
    // SAFETY: `f < FORMS`, and the `FORMS` players lie one after the other from the start of
    // the `repr(C)` table (`t`, then `raise.cands`, asserted at compile time above). The
    // pointer is derived from the whole table, so it may reach the candidates.
    unsafe { &*(x as *const TableX as *const PlayerData).add(f) }
}

impl TableX {
    /// Whether two tables hold the same: players, raise candidates, grants and the table
    /// without the grant (by address: the tables without a grant are kept once per content
    /// too).
    pub fn same(&self, o: &TableX) -> bool {
        self.t == o.t
            && self.raise == o.raise
            && self.grant == o.grant
            && self.wisdom == o.wisdom
            && same_ref(self.base, o.base)
            && same_ref(self.wbase, o.wbase)
    }

    /// A hash of what [`TableX::same`] compares (the players' stats and skills, the grants, the
    /// base's address): equal for the same tables, to find a kept table quickly.
    pub fn content_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for p in self.t.iter() {
            let s = p.stats;
            mix(u64::from_le_bytes([s[0] as u8, s[1] as u8, s[2] as u8, s[3] as u8, s[4] as u8, 0, 0, 0]));
            for w in p.skills().0 {
                mix(w);
            }
        }
        for g in [self.grant, self.wisdom] {
            mix(g.map_or(u64::MAX, |g| g.slot as u64 | (g.skill as u64) << 8));
        }
        mix(self.base.map_or(0, |b| b as *const TableX as usize as u64));
        mix(self.wbase.map_or(0, |b| b as *const TableX as usize as u64));
        h
    }

    /// A table whose match raises nobody.
    pub const fn plain(t: Table) -> TableX {
        TableX { t, raise: Raise::NONE, grant: None, wisdom: None, base: None, wbase: None }
    }

    /// (m37 r18) The table with every grant entry cleared (`self` when it holds none); `None`
    /// when a table without one is not known.
    pub fn root(&'static self) -> Option<&'static TableX> {
        let t = if self.grant.is_some() { self.base? } else { self };
        if t.wisdom.is_some() {
            t.wbase
        } else {
            Some(t)
        }
    }

    /// The table without the Wisdom grant, `grant` still held, when it is known.
    #[inline]
    pub fn wbase(&self) -> Option<&'static TableX> {
        self.wbase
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
        if s >= SLOTS || base.grant.is_some() || base.wisdom.is_some() {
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
        x.wbase = Some(base);
        Some(keep(x))
    }

    /// The table without the tracked skill enhancement, when it is known.
    #[inline]
    pub fn base(&self) -> Option<&'static TableX> {
        self.base
    }

    /// The table `t` of a match that raises `raise`, stored by `keep` (which keeps it for the
    /// life of the process: the bridge leaks it; a fast-alone game would keep it in its own
    /// arena). (m37 r18) A raise makes no table: the position holds the cell
    /// ([`Players::add`]). `None`: `raise` is not valid.
    pub fn build(t: &Table, raise: &Raise, keep: &mut dyn FnMut(TableX) -> &'static TableX) -> Option<&'static TableX> {
        TableX::build_with(t, raise, None, keep)
    }

    /// As [`TableX::build`] for a table in which a player holds the tracked skill enhancement
    /// `grant`: it leads to `base`, the table without it. `None`: `raise` is not valid, or
    /// `base` is not `t` with another player in the grant's slot and the same raise candidates.
    pub fn build_granted(
        t: &Table,
        raise: &Raise,
        grant: Grant,
        base: &'static TableX,
        keep: &mut dyn FnMut(TableX) -> &'static TableX,
    ) -> Option<&'static TableX> {
        let s = grant.slot as usize;
        if s >= SLOTS || base.raise != *raise || base.grant.is_some() {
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
        let mut x = TableX::plain(*t);
        x.raise = *raise;
        if let Some((g, base)) = grant {
            x.grant = Some(g);
            x.base = Some(base);
        }
        Some(keep(x))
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

/// The players a position reads: the match's table, and what changed in play that the position
/// holds itself (m37 r18, the strict split): the raise cells. A raise no longer moves the
/// position to another table: the raised candidate is read from the table's raise candidates
/// through the cell ([`Players::add`]).
#[cfg(not(test))]
#[derive(Clone, Copy)]
pub struct Players {
    x: &'static TableX,
    g: Option<&'static Grants>,
    /// (step 3a) Per slot the form it reads ([`FORMS`] of the table: its own player, [`IDENT`],
    /// or a raised candidate). Always below [`FORMS`]: only [`Players::add`] sets another.
    /// Derived from `cell`; equality and the hash read `cell`.
    form: [u8; SLOTS],
    /// The candidate each team's raise slot holds: 0 none, else the candidate's index + 1.
    cell: [u8; 2],
}

#[cfg(not(test))]
impl Players {
    /// The players of a table that lives as long as the process.
    #[inline]
    pub const fn shared(table: &'static TableX) -> Players {
        Players::with_grants(table, None)
    }

    /// The players of a table with the grants of its root ([`build_grants`] of the table, or
    /// of the table without its grant).
    #[inline]
    pub const fn with_grants(table: &'static TableX, grants: Option<&'static Grants>) -> Players {
        Players { x: table, g: grants, form: IDENT, cell: [0; 2] }
    }

    /// The same raise cells on another table of the match's family (a grant's or the table
    /// without it: they share the raise candidates).
    #[inline]
    fn on(&self, x: &'static TableX) -> Players {
        Players { x, g: self.g, form: self.form, cell: self.cell }
    }

    /// The slot's player is not the table's own (a raised candidate).
    #[inline]
    fn odd(&self, slot: Slot) -> bool {
        (slot as usize) < SLOTS && self.form[slot as usize] != slot
    }

    /// The grants the position can make ([`Players::with_grants`]).
    #[inline]
    pub fn grants(&self) -> Option<&'static Grants> {
        self.g
    }

    /// The table of the slot's tracked skill enhancement is taken (`add_skill_enhancement`):
    /// the prepared one when the table is the grants' root, else the one [`derive`] keeps.
    /// `false`: no such table, or the slot holds a raised candidate (no tracked skill: only
    /// stars hold one), nothing changed.
    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        if (slot as usize) >= SLOTS || self.odd(slot) {
            return false;
        }
        let t = match self.g {
            Some(g) if core::ptr::eq(self.x, g.root) => g.tracked.get(slot as usize).copied().flatten(),
            _ => derived(self.x, Change::Tracked(slot)),
        };
        self.take(t)
    }

    /// The table of the Wisdom grant of `WISDOM_SKILLS[k]` to the slot's player is taken.
    /// `false` as for [`Players::grant_tracked`] (a raised candidate: refused, the change is
    /// then unported).
    pub fn grant_wisdom(&mut self, slot: Slot, k: usize) -> bool {
        if (slot as usize) >= SLOTS || self.odd(slot) {
            return false;
        }
        let t = match self.g {
            Some(g) if core::ptr::eq(self.x, g.root) => g.wisdom.get(slot as usize).and_then(|w| w.get(k)).copied().flatten(),
            _ if k < 4 => derived(self.x, Change::Wisdom(slot, k as u8)),
            _ => None,
        };
        self.take(t)
    }

    /// (m37 round 11) The Wisdom grant `w`, made before, is taken again in a remade table
    /// (`Change::WisdomKept`: no granter asked for). `false` as for [`Players::grant_wisdom`].
    pub fn keep_wisdom(&mut self, w: Grant) -> bool {
        if (w.slot as usize) >= SLOTS || self.odd(w.slot) {
            return false;
        }
        match WISDOM_SKILLS.iter().position(|k| *k == w.skill) {
            Some(k) => {
                let t = derived(self.x, Change::WisdomKept(w.slot, k as u8));
                self.take(t)
            }
            None => false,
        }
    }

    #[inline]
    fn take(&mut self, t: Option<&'static TableX>) -> bool {
        match t {
            Some(t) => {
                *self = self.on(t);
                true
            }
            None => false,
        }
    }

    /// The Wisdom grant a player holds.
    #[inline]
    pub fn wisdom(&self) -> Option<Grant> {
        self.x.wisdom
    }

    /// The Wisdom grant is taken away (`remove_enhancements(WISDOM_SOURCE)`): the table without
    /// it. `false`: there is none, or the table does not know the player without it.
    pub fn unwisdom(&mut self) -> bool {
        match (self.x.wisdom, self.x.wbase) {
            (Some(_), Some(b)) => {
                *self = self.on(b);
                true
            }
            _ => false,
        }
    }

    /// The player of the Wisdom grant's slot without it, when the table knows him.
    #[inline]
    pub fn wisdom_base_player(&self) -> Option<&PlayerData> {
        match (self.x.wisdom, self.x.wbase) {
            (Some(g), Some(b)) => Some(&b.t[g.slot as usize]),
            _ => None,
        }
    }

    /// Which table the position reads, for the state hash: the table's address. A table lives
    /// as long as the process and whoever makes tables keeps one per content
    /// ([`set_remake`], the bridge's and the standalone start's `shared_players`), so two
    /// positions read the same table exactly when they read the same players apart from the
    /// raise cells (hashed apart, [`Players::cell`]); a table the pre-game remade (a prayer's
    /// skill, a hire, a rookie) is another table.
    #[inline]
    pub fn identity(&self) -> u64 {
        self.x as *const TableX as usize as u64
    }

    /// The raise candidates of the match.
    #[inline]
    pub fn raise(&self) -> &Raise {
        &self.x.raise
    }

    /// The players with `t` as the table of the match and `raise` as its raise candidates, made
    /// by the table maker ([`set_remake`]). (m37 round 10) After a raise, the raised player is
    /// part of the new table and his team has nothing more to raise ([`Raise::raised_away`]);
    /// from a table with a grant or a Wisdom grant whose player `t` leaves as he is, the table
    /// without it is remade and the grant taken again in the new one. `None`: a grant's player
    /// changed or its table without it is not known, no maker, or the maker could not make it
    /// (nothing changed).
    pub fn remade(&self, t: &Table, raise: &Raise) -> Option<Players> {
        self.remade_plain(t, raise, 0)
    }

    /// (m37 r14) As [`Players::remade`], with the [`Raise::zap_plain`] bits of `plain` set after
    /// the changed players' are cleared: a frog's temporaries are his original's
    /// ([`Raise::temps`], known), so his bit says they are known.
    pub fn remade_plain(&self, t: &Table, raise: &Raise, plain: u64) -> Option<Players> {
        if self.x.grant.is_some() || self.x.wisdom.is_some() {
            // (m37 r18) Every entry of the grant list cleared (the root), remade, and the
            // entries made again in the new table.
            let root = self.x.root()?;
            let mut tb = *t;
            for g in [self.x.grant, self.x.wisdom].into_iter().flatten() {
                let s = g.slot as usize;
                if s >= SLOTS || t[s] != self[s] {
                    return None;
                }
                tb[s] = root.t[s];
            }
            let b = self.on(root).remade_plain(&tb, raise, plain)?;
            return b.regranted(self.x.grant, self.x.wisdom, t);
        }
        let f = REMAKE.get()?;
        let mut r = raise.changed(&self.to_table(), t).raised_away(self.cell);
        r.zap_plain |= plain;
        f(t, &r)
    }

    /// The players with every held zapped player put back ([`Raise::unzap`]), made by the table
    /// maker: the table the game had before its zaps, when nothing else changed. A position
    /// after a raise and one with a grant are made as [`Players::remade`] makes them. `None` as
    /// there, and for a grant whose player is zapped.
    pub fn unzapped(&self) -> Option<Players> {
        let (t, r) = self.x.raise.unzap(&self.to_table());
        if self.x.grant.is_some() || self.x.wisdom.is_some() {
            if [self.x.grant, self.x.wisdom].iter().flatten().any(|g| self.x.raise.zap_slot.contains(&g.slot)) {
                return None;
            }
            let b = self.on(self.x.root()?).unzapped()?;
            return b.regranted(self.x.grant, self.x.wisdom, &t);
        }
        let f = REMAKE.get()?;
        f(&t, &r.raised_away(self.cell))
    }

    /// `self` (a table without a grant) with the grant or the Wisdom grant taken again, when the
    /// table that leads to holds `want`.
    fn regranted(self, grant: Option<Grant>, wisdom: Option<Grant>, want: &Table) -> Option<Players> {
        let mut p = self;
        let ok = grant.is_none_or(|g| p.grant_tracked(g.slot)) && wisdom.is_none_or(|w| p.keep_wisdom(w));
        if ok && p.to_table() == *want && p.x.grant == grant && p.x.wisdom == wisdom {
            Some(p)
        } else {
            None
        }
    }

    /// The candidate each team's raise slot holds: 0 none, else the candidate's index + 1.
    #[inline]
    pub fn cell(&self) -> [u8; 2] {
        self.cell
    }

    /// `team` raises its candidate `choice` into its raise slot (the position's cell; the table
    /// stays). `false`: there is no such candidate, the team raised already, or the slot holds
    /// a granted player (nothing changed).
    pub fn add(&mut self, team: usize, choice: usize) -> bool {
        if team >= 2 || choice >= RAISE_CANDIDATES {
            return false;
        }
        let r = &self.x.raise;
        if !r.held[team] || self.cell[team] != 0 || choice >= r.n[team] as usize {
            return false;
        }
        let slot = r.slot[team];
        if (slot as usize) >= SLOTS || [self.x.grant, self.x.wisdom].iter().flatten().any(|g| g.slot == slot) {
            return false;
        }
        if !self.set_form(slot, CAND_FORM + team * RAISE_CANDIDATES + choice) {
            return false;
        }
        self.cell[team] = choice as u8 + 1;
        true
    }

    /// The one writer of a slot's form byte: `false` (nothing changed) for a slot or a form out
    /// of range ([`valid_form`]).
    fn set_form(&mut self, slot: Slot, f: usize) -> bool {
        debug_assert!(valid_form(f) && (slot as usize) < SLOTS, "a form out of range");
        if !valid_form(f) || (slot as usize) >= SLOTS {
            return false;
        }
        self.form[slot as usize] = f as u8;
        true
    }

    /// The tracked skill enhancement a player holds ([`Grant`]).
    #[inline]
    pub fn grant(&self) -> Option<Grant> {
        self.x.grant
    }

    /// The player of the grant's slot without the enhancement, when the table knows him.
    #[inline]
    pub fn base_player(&self) -> Option<&PlayerData> {
        match (self.x.grant, self.x.base) {
            (Some(g), Some(b)) => Some(&b.t[g.slot as usize]),
            _ => None,
        }
    }

    /// The enhancement is taken away (`remove_enhancements(skill name)`): the table without
    /// it. `false`: there is none, or the table does not know the player without it (nothing
    /// changed).
    pub fn ungrant(&mut self) -> bool {
        match (self.x.grant, self.x.base) {
            (Some(_), Some(b)) => {
                *self = self.on(b);
                true
            }
            _ => false,
        }
    }
}

/// (m37 r18, the strict split step 1) A player is read by his slot only: no reader takes the
/// table as a whole, so the players can be held per slot (step 2: the raise cells) with no
/// reader changed again.
#[cfg(not(test))]
impl core::ops::Index<usize> for Players {
    type Output = PlayerData;

    #[inline]
    fn index(&self, slot: usize) -> &PlayerData {
        // Branch-free: the slot's form among the table's forms.
        form_at(self.x, self.form[slot] as usize)
    }
}

#[cfg(not(test))]
impl Players {
    /// The players by slot, in slot order.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &PlayerData> + '_ {
        (0..SLOTS).map(move |s| &self[s])
    }

    /// The players by slot as a table (a copy: for the pre-game changes and the conversion).
    #[inline]
    pub fn to_table(&self) -> Table {
        let mut t = self.x.t;
        if self.form != IDENT {
            let mut s = 0;
            while s < SLOTS {
                t[s] = self[s];
                s += 1;
            }
        }
        t
    }

    /// Whether two positions read the same players without a look at them: the one shared
    /// table with the same raise cells.
    #[inline]
    pub fn shares_table(&self, o: &Players) -> bool {
        core::ptr::eq(self.x, o.x) && self.cell == o.cell
    }
}

impl Players {
    /// [`BLANK`].
    #[inline]
    pub fn blank() -> Players {
        Players::shared(&BLANK)
    }

    /// (m37 round 10) Whether the slot's player lists `a` before `b` among his skills as the
    /// engine lists them (`Player::all_skill_ids`: the roster's, then the extra, then the
    /// temporary ones), for the free jump skills Pogo, Leap and Very Long Legs (the ones
    /// `find_free_skills` reads in that order). `None`: another skill, the same skill twice, or a
    /// skill the player does not have. Nothing is stored; the order is the rule [`JUMP_ORDER`]
    /// gives:
    /// - a frog (a slot with a zap entry, `Raise::zap_slot`): Very Long Legs, then Leap
    ///   (`ZappedPosition`'s skills; he has no Pogo);
    /// - any other player: Pogo, Leap, Very Long Legs. No bb2025 roster or star holds two of
    ///   them but the Slann positions (Leap, Very Long Legs, in that order) and none can be given
    ///   Pogo (a special-rule skill); a learned skill comes after the roster's and the extra ones
    ///   (m37 round 11: the trained skill of `Raise::temps` ranks last, so Intensive Training's
    ///   Leap for a mercenary hired with Very Long Legs stands after it, as the engine lists
    ///   them; Intensive Training comes once a team, rolls are drawn without repeats). A team
    ///   file whose extra skills break it is refused at the bridge's entry
    ///   (`runner::jump_order_held`).
    pub fn skill_before(&self, slot: Slot, a: crate::enums::SkillId, b: crate::enums::SkillId) -> Option<bool> {
        let s = slot as usize;
        if s >= SLOTS || a == b {
            return None;
        }
        let p = &self[s];
        if !p.has_skill(a) || !p.has_skill(b) {
            return None;
        }
        // (m37 r14) The order held for the slot (`Raise::jump`: the engine's list where it is
        // not the rule's, the frog's after a zap) comes first.
        let code = self.raise().jump[s];
        if code != 0 {
            let ia = jump::place(code, a)?;
            let ib = jump::place(code, b)?;
            return Some(ia < ib);
        }
        let order: &[crate::enums::SkillId] = &JUMP_ORDER;
        // (m37 round 11) A skill Intensive Training taught him is a temporary one and comes
        // after the roster's and the extra ones (`Raise::temps`, the trained skill; the
        // conversion records it the same way): a Leap learned next to a mercenary's Very Long
        // Legs stands after it.
        let trained = if self.raise().temps_known(slot) { self.raise().temps[s] >> temp::TRAINED_SHIFT } else { 0 };
        let rank = |k: crate::enums::SkillId| {
            order.iter().position(|x| *x == k).map(|i| if trained == k as u16 + 1 { i + order.len() } else { i })
        };
        let ia = rank(a)?;
        let ib = rank(b)?;
        Some(ia < ib)
    }
}

/// The free jump skills of a player as the engine lists them ([`Players::skill_before`]).
pub const JUMP_ORDER: [crate::enums::SkillId; 3] = [crate::enums::SkillId::Pogo, crate::enums::SkillId::Leap, crate::enums::SkillId::VeryLongLegs];
/// The frog's ([`Players::skill_before`]): `ZappedPosition`'s Very Long Legs, then Leap.
pub const JUMP_ORDER_FROG: [crate::enums::SkillId; 2] = [crate::enums::SkillId::VeryLongLegs, crate::enums::SkillId::Leap];

#[cfg(test)]
#[derive(Clone, Copy)]
pub struct Players {
    t: Table,
    raise: Raise,
    cell: [u8; 2],
    grant: Option<Grant>,
    wisdom: Option<Grant>,
    /// With `grant`: the player of its slot without it.
    base: Option<PlayerData>,
    /// With `wisdom`: the player of its slot without it.
    wbase: Option<PlayerData>,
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
        let base = match (table.grant, table.base) {
            (Some(g), Some(b)) => Some(b.t[g.slot as usize]),
            _ => None,
        };
        let wbase = match (table.wisdom, table.wbase) {
            (Some(g), Some(b)) => Some(b.t[g.slot as usize]),
            _ => None,
        };
        Players { t: table.t, raise: table.raise, cell: [0; 2], grant: table.grant, wisdom: table.wisdom, base, wbase, grants }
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

    /// As the shared table's (`Change::Tracked`), made in place: the grants of the test's table
    /// must hold the slot's grant (as the prepared tables do); a Wisdom grant may be held.
    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        let s = slot as usize;
        let Some(t) = self.grants.and_then(|g| g.tracked.get(s).copied().flatten()) else { return false };
        let (Some(g), None) = (t.grant, self.grant) else { return false };
        let Some(p) = tracked_enhancement(&self.t[s], g.skill) else { return false };
        self.base = Some(self.t[s]);
        if let (Some(w), Some(wb)) = (self.wisdom, self.wbase) {
            if w.slot == slot {
                let Some(q) = tracked_enhancement(&wb, g.skill) else { return false };
                self.wbase = Some(q);
            }
        }
        self.t[s] = p;
        self.grant = Some(g);
        true
    }

    pub fn grant_wisdom(&mut self, slot: Slot, k: usize) -> bool {
        let t = self.grants.and_then(|g| g.wisdom.get(slot as usize).and_then(|w| w.get(k)).copied().flatten());
        match t.and_then(|t| t.wisdom) {
            Some(w) => self.keep_wisdom(w),
            None => false,
        }
    }

    /// As the shared table's (`Change::WisdomKept`), made in place; a tracked grant may be held.
    pub fn keep_wisdom(&mut self, w: Grant) -> bool {
        let s = w.slot as usize;
        if s >= SLOTS || self.wisdom.is_some() || !WISDOM_SKILLS.contains(&w.skill) {
            return false;
        }
        let p = self.t[s];
        if p == PlayerData::EMPTY || p.has_skill(w.skill) {
            return false;
        }
        self.wbase = Some(p);
        if let (Some(g), Some(b)) = (self.grant, self.base) {
            if g.slot == w.slot {
                self.base = Some(wisdom_enhancement(&b, w.skill));
            }
        }
        self.t[s] = wisdom_enhancement(&p, w.skill);
        self.wisdom = Some(w);
        true
    }

    #[inline]
    pub fn wisdom(&self) -> Option<Grant> {
        self.wisdom
    }

    pub fn unwisdom(&mut self) -> bool {
        match (self.wisdom, self.wbase) {
            (Some(w), Some(b)) => {
                self.t[w.slot as usize] = b;
                if let (Some(g), Some(gb)) = (self.grant, self.base) {
                    if g.slot == w.slot {
                        self.base = Some(without_wisdom(&gb, w.skill));
                    }
                }
                self.wisdom = None;
                self.wbase = None;
                true
            }
            _ => false,
        }
    }

    #[inline]
    pub fn wisdom_base_player(&self) -> Option<&PlayerData> {
        if self.wisdom.is_some() {
            self.wbase.as_ref()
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
                // The Wisdom grant on the same player: without it he is now the player
                // without both.
                if let Some(w) = self.wisdom.filter(|w| w.slot == g.slot) {
                    self.wbase = Some(without_wisdom(&b, w.skill));
                }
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

    /// As the shared table's: the test position's own table becomes `t` (no maker needed); a
    /// raised team's candidates go ([`Raise::raised_away`]), a grant whose player stays as he is
    /// stays.
    pub fn remade(&self, t: &Table, raise: &Raise) -> Option<Players> {
        self.remade_plain(t, raise, 0)
    }

    /// As the shared table's.
    pub fn remade_plain(&self, t: &Table, raise: &Raise, plain: u64) -> Option<Players> {
        if !raise.valid() {
            return None;
        }
        if self.grant.is_some_and(|g| self.base.is_none() || t[g.slot as usize] != self.t[g.slot as usize])
            || self.wisdom.is_some_and(|g| self.wbase.is_none() || t[g.slot as usize] != self.t[g.slot as usize])
        {
            return None;
        }
        let mut p = *self;
        p.raise = raise.changed(&self.t, t).raised_away(self.cell);
        p.raise.zap_plain |= plain;
        p.cell = [0; 2];
        p.t = *t;
        p.grants = None;
        Some(p)
    }

    /// As the shared table's.
    pub fn unzapped(&self) -> Option<Players> {
        if self.grant.is_some_and(|g| self.base.is_none() || self.raise.zap_slot.contains(&g.slot))
            || self.wisdom.is_some_and(|g| self.wbase.is_none() || self.raise.zap_slot.contains(&g.slot))
        {
            return None;
        }
        let (t, r) = self.raise.unzap(&self.t);
        let mut p = *self;
        p.raise = r.raised_away(self.cell);
        p.cell = [0; 2];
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
impl Players {
    /// As the shared table's.
    #[inline]
    pub fn to_table(&self) -> Table {
        self.t
    }

    /// A test position owns its table: the same table only for the same object.
    #[inline]
    pub fn shares_table(&self, o: &Players) -> bool {
        core::ptr::eq(self, o)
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
        // (m37 r14) A trained Dirty Player: the skill (its value is never read).
        assert!(temp::apply(&p, (SkillId::DirtyPlayer as u16 + 1) << temp::TRAINED_SHIFT).unwrap().has_skill(SkillId::DirtyPlayer));
        // Bad Habits next to a trained Loner: two values, none.
        assert!(temp::apply(&p, temp::LONER | (SkillId::Loner as u16 + 1) << temp::TRAINED_SHIFT).is_none());
        let mut r = Raise::NONE;
        r.zap_plain = 1 << 3;
        let r = r.with_temp(3, temp::STAB).with_temp(3, temp::PRO).with_temp(4, temp::STAB);
        assert_eq!((r.temps[3], r.temps[4], r.zap_plain), (temp::STAB | temp::PRO, 0, 0));
        assert!(r.temps_known(3) && !r.temps_known(4));
    }

    /// m37 round 10: the order of the free jump skills (`Players::skill_before`): a Slann
    /// (Leap, Very Long Legs), a Pogo player who learned Leap (Pogo first), the frog (Very Long
    /// Legs, `ZappedPosition`, then Leap); None for another skill, one he lacks, or a == b.
    #[test]
    fn the_free_jump_skills_in_the_engines_order() {
        use crate::enums::SkillId::{Block, Leap, Pogo, VeryLongLegs};
        let with = |ks: &[crate::enums::SkillId]| {
            let mut s = SkillSet::EMPTY;
            for k in ks {
                s.insert(*k);
            }
            PlayerData::new([6, 3, 3, 4, 8], s, crate::props::PropSet::EMPTY)
        };
        let mut pos = Position::blank();
        pos.players[1] = with(&[Leap, VeryLongLegs]);
        pos.players[2] = with(&[Pogo, Leap]);
        pos.players[3] = with(&[Leap, VeryLongLegs, Block]);
        // (m37 round 11) A mercenary hired with Very Long Legs who learned Leap (Intensive
        // Training, the trained skill recorded): Very Long Legs first.
        pos.players[4] = with(&[Leap, VeryLongLegs]);
        let mut r = *pos.players.raise();
        let orig = pos.players[3];
        r = r.with_zapped(3, orig).unwrap();
        r.temps[4] = (Leap as u16 + 1) << temp::TRAINED_SHIFT;
        pos.players.set_raise(r);
        let p = &pos.players;
        assert_eq!((p.skill_before(4, VeryLongLegs, Leap), p.skill_before(4, Leap, VeryLongLegs)), (Some(true), Some(false)));
        assert_eq!((p.skill_before(1, Leap, VeryLongLegs), p.skill_before(1, VeryLongLegs, Leap)), (Some(true), Some(false)));
        assert_eq!((p.skill_before(2, Pogo, Leap), p.skill_before(2, Leap, Pogo)), (Some(true), Some(false)));
        assert_eq!(p.skill_before(3, VeryLongLegs, Leap), Some(true));
        assert_eq!(p.skill_before(1, Leap, Leap), None);
        assert_eq!(p.skill_before(1, Pogo, Leap), None);
        assert_eq!(p.skill_before(3, Block, Leap), None);
        assert_eq!(p.skill_before(crate::board::SLOTS as Slot, Leap, VeryLongLegs), None);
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

    /// (m37 r18 step 3a) The form read: every form of a full table (32 players a side, five
    /// candidates a team, each player told apart by his stats) is read through the pointer as
    /// the table holds it; a form out of range is refused ([`valid_form`]).
    #[test]
    fn every_form_of_a_full_table_reads_its_player() {
        let p = |i: usize| PlayerData::new([(i % 100) as i8, (i / 100) as i8 + 1, 3, 4, 8], SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        let mut t = [PlayerData::EMPTY; SLOTS];
        for (i, d) in t.iter_mut().enumerate() {
            *d = p(i);
        }
        let mut x = std::boxed::Box::new(TableX::plain(t));
        for team in 0..2 {
            for c in 0..RAISE_CANDIDATES {
                x.raise.cands[team][c] = p(CAND_FORM + team * RAISE_CANDIDATES + c);
            }
        }
        for f in 0..FORMS {
            assert!(valid_form(f));
            let want = if f < CAND_FORM { x.t[f] } else { x.raise.cands[(f - CAND_FORM) / RAISE_CANDIDATES][(f - CAND_FORM) % RAISE_CANDIDATES] };
            assert_eq!(*form_at(&x, f), want, "form {f}");
            assert_eq!(*form_at(&x, f), p(f), "form {f}");
        }
        assert!(!valid_form(FORMS) && !valid_form(255));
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

    /// (m37 r18) A raise makes no table: the match's table holds its candidates and nothing
    /// else; a team whose candidates are not held is built as given; a slot outside the team is
    /// refused. (The raise itself is the position's cell: `Players::add`, tested in the test
    /// build below and, for the shared table, in the bridge's and the start's tests.)
    #[test]
    fn a_raise_makes_no_table() {
        let mut base = [PlayerData::EMPTY; SLOTS];
        base[0] = cand(7);
        let root = TableX::build(&base, &raise(), &mut keep).unwrap();
        assert_eq!((root.t, root.raise), (base, raise()));
        let mut r = raise();
        r.held[1] = false;
        assert_eq!(TableX::build(&base, &r, &mut keep).unwrap().raise, r);
        // A slot outside the team is refused.
        let mut r = raise();
        r.slot[1] = 12;
        assert!(TableX::build(&base, &r, &mut keep).is_none());
    }

    /// A table with a tracked skill enhancement leads to the table without it (the one player
    /// differs) and names the grant. A base that differs elsewhere is refused.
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

    /// `derive` with a store that keeps one table per content: a grant leads back to its root;
    /// the same grant made twice is the same table; a second grant and a player without the
    /// tracked skill are refused, and nothing is stored for them; `build_grants` prepares
    /// exactly what `derive` makes from the root.
    #[test]
    fn a_grant_is_kept_once_and_leads_back_to_its_root() {
        use crate::enums::SkillId;
        let kept: &'static std::sync::Mutex<std::vec::Vec<&'static TableX>> =
            std::boxed::Box::leak(std::boxed::Box::new(std::sync::Mutex::new(std::vec::Vec::new())));
        let mut store = |x: TableX| -> &'static TableX {
            let mut v = kept.lock().unwrap();
            if let Some(t) = v.iter().find(|t| t.same(&x)) {
                assert_eq!(t.content_hash(), x.content_hash());
                return t;
            }
            let t: &'static TableX = std::boxed::Box::leak(std::boxed::Box::new(x));
            v.push(t);
            t
        };
        let mut t = [PlayerData::EMPTY; SLOTS];
        t[3] = cand(6);
        let mut s = SkillSet::EMPTY;
        s.insert(SkillId::Incorporeal);
        t[3].set_skills(s);
        let root = TableX::build(&t, &raise(), &mut store).unwrap();
        let g = Grant { slot: 3, skill: SkillId::Incorporeal };
        let a = derive(root, Change::Tracked(3), &mut store).unwrap();
        assert_eq!((a.grant, a.raise), (Some(g), raise()));
        assert!(a.t[3].has_prop(crate::props::prop::IGNORE_TACKLEZONES_WHEN_MOVING));
        assert!(core::ptr::eq(a.base().unwrap(), root));
        assert!(core::ptr::eq(derive(root, Change::Tracked(3), &mut store).unwrap(), a));
        // Refused, nothing stored.
        let n = kept.lock().unwrap().len();
        assert!(derive(a, Change::Tracked(3), &mut store).is_none());
        assert!(derive(root, Change::Tracked(4), &mut store).is_none());
        assert_eq!(kept.lock().unwrap().len(), n);
        let gs = build_grants(root, &mut store).unwrap();
        assert!(core::ptr::eq(gs.tracked[3].unwrap(), a));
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
