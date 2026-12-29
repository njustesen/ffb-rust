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
#[cfg(test)]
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
#[derive(Clone, Copy, Eq, Debug)]
pub struct Raise {
    /// The candidates' `PlayerData`, in the order of `n`.
    pub cands: [[PlayerData; RAISE_CANDIDATES]; 2],
    /// (m37 r18, step 3b) The frogs (`special_effect::zapped` with the player's temporaries,
    /// [`Raise::temps`]): per table player (where his temporaries are known, else EMPTY) and
    /// per raise candidate, in the order of the forms ([`FROG_FORM`]). Derived from the table
    /// and the candidates when the table is kept ([`TableX::fill_frogs`]); a grant's table
    /// holds its holder's frog with the grant ([`derive`]).
    pub frogs: [PlayerData; FROG_FORMS],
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
    /// clears the bit of every slot whose player it changes. (m37 r18 step 3b) It is the table
    /// player's: a slot that reads its frog form has his temporaries known whatever the bit
    /// ([`Players::temps_known`]).
    pub zap_plain: u64,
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
    /// trained skill last). Set by the conversion where the engine's list differs. The table
    /// player's: a slot that reads its frog form lists the frog's ([`jump::FROG`],
    /// [`Players::jump`]).
    pub jump: [u8; SLOTS],
}

/// (m37 r18 step 3b) Two raises are the same without their frogs: the frogs are derived from
/// the table, the candidates, the codes and the grant ([`TableX::fill_frogs`], [`derive`]), so
/// a raise as the conversion builds it (no frogs yet) finds the kept table that holds them.
impl PartialEq for Raise {
    fn eq(&self, o: &Raise) -> bool {
        self.cands == o.cands
            && self.held == o.held
            && self.n == o.n
            && self.missing == o.missing
            && self.slot == o.slot
            && self.hires == o.hires
            && self.zap_plain == o.zap_plain
            && self.temps == o.temps
            && self.jump == o.jump
    }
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
        // (Saturating: a stat past the i8 range is refused elsewhere, never wrapped here.)
        let sum = if v.saturating_add(delta) > max { max } else { v.saturating_add(delta) };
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
    // (m37 r18 step 7) As the slot's origin holds them (a hired player's, a moved player's).
    let cats = players.categories(slot);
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
        frogs: [PlayerData::EMPTY; FROG_FORMS],
        hires: Hires::NONE,
        zap_plain: 0,
        temps: [0; SLOTS],
        jump: [0; SLOTS],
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
        r.jump[s] = learned_jump(r.jump[s], p, k);
        r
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

/// The index of a Wisdom skill in [`WISDOM_SKILLS`].
#[inline]
pub fn wisdom_index(skill: crate::enums::SkillId) -> Option<usize> {
    WISDOM_SKILLS.iter().position(|k| *k == skill)
}

/// (m37 r18 step 4) The grant code of a variant form: bit 0 the tracked skill enhancement, bits
/// 1 to 3 the Wisdom skill's index + 1 (0: no Wisdom grant). Code 0 is the form itself.
pub const VCODES: usize = 10;

/// The grant code of a tracked grant `tracked` and the Wisdom grant of `WISDOM_SKILLS[k]`.
#[inline]
pub const fn vcode(tracked: bool, wisdom: Option<usize>) -> u8 {
    tracked as u8
        | match wisdom {
            Some(k) => ((k + 1) << 1) as u8,
            None => 0,
        }
}

/// (m37 r18 step 5) The key of a variant form: its base form (bits 0 to 11), its grant code
/// ([`vcode`], bits 12 to 15) and the temporaries ([`temp`] code, bits 16 to 31). A form of the
/// table itself is its own key (code and temporaries 0). The state hash and the codec read a
/// slot's key, never the index of an appended form ([`Players::key`]). (Step 7) A base form is a
/// form of the table (below [`FORMS`]) or a virtual base ([`VBASE`]: a hired player, a rookie,
/// the empty slot a removal leaves; [`VFROG`] set for its frog).
#[inline]
pub const fn vkey(base: usize, code: u8, temps: u16) -> u32 {
    (base as u32 & 0xFFF) | (code as u32 & 0xF) << 12 | (temps as u32) << 16
}

/// (m37 r18 step 7) The first virtual base ([`vkey`]): virtual base `v` is the position's
/// `vb[v - VBASE]` ([`Players`]), a form appended to the table's store with its origin
/// ([`origin`]). Below [`VFROG`].
pub const VBASE: usize = FORMS;
/// The bit of a virtual base's frog ([`vkey`]): `v | VFROG` is the frog of virtual base `v`.
pub const VFROG: usize = 0x800;

/// (m37 r18 step 7) The origin of a virtual base: what the slot's player was made from, the
/// metadata of the player ([`Players::categories`], [`Players::trainable`], [`Players::hire_kind`],
/// [`Players::hire_name`]) read through it. Bits 14 and 15 the kind ([`origin::HIRE`],
/// [`origin::ROOKIE`], [`origin::EMPTY`]), bit 13 the team, bits 8 to 12 the candidate, bits 0 to
/// 7 a mercenary's extra skill (its id + 1, 0 none).
pub mod origin {
    pub const HIRE: u16 = 1 << 14;
    pub const ROOKIE: u16 = 2 << 14;
    pub const EMPTY: u16 = 3 << 14;
    pub const KIND: u16 = 3 << 14;

    /// A hire of candidate `c` of team `t`, with the mercenary's extra skill `extra`.
    #[inline]
    pub const fn hire(t: usize, c: usize, extra: Option<crate::enums::SkillId>) -> u16 {
        HIRE | (t as u16 & 1) << 13 | (c as u16 & 0x1F) << 8 | match extra {
            Some(k) => (k as u16 + 1) & 0xFF,
            None => 0,
        }
    }

    /// Rookie candidate `c` of team `t`.
    #[inline]
    pub const fn rookie(t: usize, c: usize) -> u16 {
        ROOKIE | (t as u16 & 1) << 13 | (c as u16 & 0x1F) << 8
    }

    /// The team and the candidate of an origin.
    #[inline]
    pub const fn team_cand(o: u16) -> (usize, usize) {
        ((o >> 13 & 1) as usize, (o >> 8 & 0x1F) as usize)
    }

    /// A mercenary's extra skill.
    #[inline]
    pub fn extra(o: u16) -> Option<crate::enums::SkillId> {
        crate::enums::SkillId::ALL.get(((o & 0xFF) as usize).wrapping_sub(1)).copied()
    }
}

/// (m37 r18 step 4, the grants in the position) The variant forms of a table: each player the
/// game can make with a grant, made once when the table is kept, so a grant makes no table and
/// the position's form index reads the granted player as it reads any other. The forms of the
/// table ([`FORMS`], as the table holds them) come first in `forms`, then the variants in the
/// order of `key` (each variant's [`vkey`], strictly increasing): a position whose table has
/// variants reads `forms` instead of the table itself ([`Players`]).
/// Only what the game can reach ([`TableX::each_variant`]): a tracked holder's grant, and for a
/// team with a granter each player's and each frog's Wisdom grants (with the tracked one for a
/// tracked holder). A table without any has none ([`TableX::var`] `None`): its positions read
/// the table itself. (Step 5) The temporaries' forms are appended in the pre-game to the
/// table's store, after these ([`Players::add_temp`], [`set_append`]).
#[derive(Clone, Copy)]
pub struct Variants {
    forms: &'static [PlayerData],
    key: &'static [u32],
}

impl Variants {
    /// The number of forms, the table's and the variants.
    #[inline]
    pub fn len(&self) -> usize {
        self.forms.len()
    }

    /// Never: a table with no variant holds none.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    /// The form of the variant `(base, code)` without temporaries, when the table holds it.
    #[inline]
    pub fn find(&self, base: usize, code: u8) -> Option<usize> {
        self.key.binary_search(&vkey(base, code, 0)).ok().map(|i| FORMS + i)
    }

    /// The forms, the table's and the variants.
    #[inline]
    pub fn forms(&self) -> &'static [PlayerData] {
        self.forms
    }

    /// The variants' keys, in the order of their forms.
    #[inline]
    pub fn keys(&self) -> &'static [u32] {
        self.key
    }
}

/// (m37 r18 step 5) What appends forms to a table's store: given the table, the forms and keys
/// a position reads now (a prefix of the store) and the new forms (each its [`vkey`] and the
/// player), the store's forms and keys with them (one key once: a key held already is not
/// appended again). The store never moves or frees what it handed out, so a position made
/// before an append keeps reading its forms for ever. Called in the pre-game only (a prayer,
/// Intensive Training, a table remade with temporaries carried), never by `legal` or on a copy;
/// two threads appending at once are kept apart by the store's lock (the second finds the key
/// held). `None`: not made (the change is then refused). Set by whoever keeps the tables
/// ([`set_append`]: `ffb_fast_start::game_start::append_forms`).
/// (Step 7) With the virtual bases the position reads (a prefix of the store's, [`Players`]'
/// `vb`), and `vbase`: a virtual base of this origin and player to hold (appended once per
/// origin: the form with the key `vkey(v, 0, 0)` for the next virtual base `v`, and its entry).
pub type Append = fn(
    &'static TableX,
    &'static [PlayerData],
    &'static [u32],
    &'static [u32],
    &[(u32, PlayerData)],
    Option<(u16, PlayerData)>,
) -> Option<(&'static [PlayerData], &'static [u32], &'static [u32])>;

static APPEND: std::sync::OnceLock<Append> = std::sync::OnceLock::new();

/// Sets the form store of [`Players::add_temp`] (the first call wins).
pub fn set_append(f: Append) {
    let _ = APPEND.set(f);
}

/// Whether a form store is set.
pub fn append_set() -> bool {
    APPEND.get().is_some()
}

/// The most forms one player's temporaries add (his own and his frog's, the tracked grant, four
/// Wisdom grants with and without it, four on his frog).
const SLOT_VARIANTS: usize = 16;

/// A players' table with the raise candidates of its match and the tables a raise leads to.
/// The table is the first field (`repr(C)`): a reference to a `TableX` reads its players with
/// no offset.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TableX {
    pub t: Table,
    pub raise: Raise,
    /// (m37 r18 step 4) The variant forms ([`Variants`]): set once, when the table is kept
    /// ([`TableX::set_variants`]); derived from the rest, so [`TableX::same`] leaves it out.
    var: Option<Variants>,
}

/// (m37 r18, the strict split step 3a) The forms a position's slot can read, by index: the
/// table's players (`0..SLOTS`, the slot's own: [`IDENT`]), then each team's raise candidates
/// (`CAND_FORM + team * RAISE_CANDIDATES + choice`). They lie one after the other in a
/// [`TableX`] (`t`, then `raise.cands`), which the read relies on. (Step 3b) Then the frog of
/// each of those forms, in the same order (`FROG_FORM + f` for form `f`: `raise.frogs`).
pub const CAND_FORM: usize = SLOTS;
/// The first frog form ([`Raise::frogs`]).
pub const FROG_FORM: usize = CAND_FORM + 2 * RAISE_CANDIDATES;
/// The number of frog forms: one per form below [`FROG_FORM`].
pub const FROG_FORMS: usize = FROG_FORM;
/// The number of forms a [`TableX`] holds.
pub const FORMS: usize = FROG_FORM + FROG_FORMS;

/// The player `p` zapped (`Game::add_zapped_player`): the bb2025 frog's stats (MA 5, ST 1,
/// AG 2, PA 0, AV 5) and skills (Dodge, No Ball, Titchy, Stunty, Very Long Legs, Leap: his own
/// starting and extra skills gone), no keywords, no lineman, no thrall; his niggling injuries
/// and his type stay (his temporaries: `temp::apply` with his code). The per-player values of
/// skills he no longer has go back to what a player without them reads.
/// (`special_effect::zapped` until m37 r18 step 3b: the table's frogs are made from it.)
pub fn frog(p: &PlayerData) -> PlayerData {
    use crate::enums::SkillId;
    let mut skills = SkillSet::EMPTY;
    for s in [SkillId::Dodge, SkillId::NoBall, SkillId::Titchy, SkillId::Stunty, SkillId::VeryLongLegs, SkillId::Leap] {
        skills.insert(s);
    }
    let mut d = PlayerData::new([5, 1, 2, 0, 5], skills, crate::props::PropSet::EMPTY);
    d.niggling = p.niggling;
    d.star = p.star;
    d
}

/// The frog form of form `f` (a frog's own form for a frog: zapped again he stays the frog,
/// `special_effect::zapped` reads only what the frog keeps of his original).
#[inline]
pub const fn frog_of(f: usize) -> usize {
    if f < FROG_FORM {
        FROG_FORM + f
    } else {
        f
    }
}

/// Whether form `f` is a frog's.
#[inline]
pub const fn is_frog(f: usize) -> bool {
    f >= FROG_FORM && f < FORMS
}

/// Every slot reads its own player of the table.
pub const IDENT: [u16; SLOTS] = {
    let mut a = [0u16; SLOTS];
    let mut i = 0;
    while i < SLOTS {
        a[i] = i as u16;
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
        && core::mem::offset_of!(Raise, frogs) == 2 * RAISE_CANDIDATES * core::mem::size_of::<PlayerData>()
        && FORMS <= 256
);

/// Whether `f` names a form of a table ([`FORMS`]). Every writer of a position's form byte
/// checks it ([`Players`]' setter), and so must any path that takes form bytes from outside.
#[inline]
pub const fn valid_form(f: usize) -> bool {
    f < FORMS
}

/// Whether the table does not know the frog of its player `s` (his temporaries not known).
#[cfg_attr(test, allow(dead_code))]
fn raw_frog_unknown(x: &TableX, s: usize) -> bool {
    s >= SLOTS || x.raise.frogs[s] == PlayerData::EMPTY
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
    /// Whether two tables hold the same: players and raise candidates (the frogs and the
    /// variants are derived from them).
    pub fn same(&self, o: &TableX) -> bool {
        self.t == o.t && self.raise == o.raise
    }

    /// A hash of what [`TableX::same`] compares (the players' stats and skills): equal for the
    /// same tables, to find a kept table quickly.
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
        h
    }

    /// (m37 r18 step 3b) `raise.frogs` from the table and the candidates: each form's frog
    /// (`special_effect::zapped` with the player's temporaries, kept by the frog), EMPTY for an
    /// empty slot or one whose temporaries are not known (his zap is refused).
    pub fn fill_frogs(&mut self) {
        let mut f = 0;
        while f < FROG_FORM {
            let (p, code) = if f < CAND_FORM {
                (self.t[f], if self.raise.temps_known(f as Slot) { Some(self.raise.temps[f]) } else { None })
            } else {
                let k = f - CAND_FORM;
                (self.raise.cands[k / RAISE_CANDIDATES][k % RAISE_CANDIDATES], Some(0))
            };
            self.raise.frogs[f] = match code {
                Some(c) if p != PlayerData::EMPTY => temp::apply(&frog(&p), c).unwrap_or(PlayerData::EMPTY),
                _ => PlayerData::EMPTY,
            };
            f += 1;
        }
    }

    /// A table whose match raises nobody.
    pub const fn plain(t: Table) -> TableX {
        TableX { t, raise: Raise::NONE, var: None }
    }

    /// The table's form `f` ([`FORMS`]) as the table holds it; a form out of range reads the
    /// table's first player.
    #[inline]
    pub fn form(&self, f: usize) -> &PlayerData {
        form_at(self, f)
    }

    /// The variant forms, when the table holds any ([`TableX::set_variants`]).
    #[inline]
    pub fn var(&self) -> Option<&Variants> {
        self.var.as_ref()
    }

    /// (m37 r18 step 4) Every variant form the game can reach in this table ([`Variants`]),
    /// each as its base form, its grant code ([`vcode`]) and the player:
    /// - a table player with his one tracked skill ([`TRACKED`], `only_tracked`): the tracked
    ///   skill enhancement (his frog has no tracked skill, a raised candidate takes no grant);
    /// - on a team with a player who can grant (`CAN_GRANT_SKILLS_TO_TEAM_MATES`, a table
    ///   player or a raise candidate of the team): each table player's and each known frog's
    ///   Wisdom grant of each skill he lacks, with the tracked one too for a tracked holder.
    ///
    /// Nothing for a table with neither.
    pub fn each_variant(&self, out: &mut dyn FnMut(usize, u8, PlayerData)) {
        let granter = self.granters();
        for s in 0..SLOTS {
            let ok = self.slot_variants(s, 0, granter[s / TEAM_SLOTS], out);
            debug_assert!(ok, "the table's own players with no temporaries");
        }
    }

    /// Per team: a player who can grant (`CAN_GRANT_SKILLS_TO_TEAM_MATES`) is a table player or
    /// a raise candidate of the team.
    pub fn granters(&self) -> [bool; 2] {
        let can = crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        let mut granter = [false; 2];
        for s in 0..SLOTS {
            if self.t[s].has_prop(can) {
                granter[s / TEAM_SLOTS] = true;
            }
        }
        for (team, cands) in self.raise.cands.iter().enumerate() {
            if cands.iter().any(|c| c.has_prop(can)) {
                granter[team] = true;
            }
        }
        granter
    }

    /// (m37 r18 step 5) The variant forms of the table player `s` with the temporaries `t`
    /// ([`temp::apply`] on him and on his frog), each as its base form, its grant code and the
    /// player: with `t` not 0 his own form and his known frog's with them first (code 0); then,
    /// as [`TableX::each_variant`], his tracked grant and, on a granter's team (`granter`), his
    /// and his known frog's Wisdom grants. `false`: a code the fast core cannot give him (an
    /// empty slot, `temp::apply` refused, or temporaries on a player the table holds with some).
    pub fn slot_variants(&self, s: usize, t: u16, granter: bool, out: &mut dyn FnMut(usize, u8, PlayerData)) -> bool {
        if s >= SLOTS {
            return false;
        }
        if t != 0 && self.raise.temps[s] != 0 && self.t[s] != PlayerData::EMPTY {
            return false;
        }
        base_variants(s, &self.t[s], &self.raise.frogs[s], t, granter, out)
    }

    /// (m37 r18 step 4) Sets the variant forms, made by whoever keeps the table (the store of
    /// `ffb-fast-start`, which keeps them for the life of the process): `forms` the table's
    /// [`FORMS`] forms and then the variants, `key` each variant's [`vkey`] (no temporaries),
    /// strictly increasing. `false`, nothing set: they are not exactly the table's forms and
    /// [`TableX::each_variant`] (in any other order, or with anything missing or added).
    pub fn set_variants(&mut self, forms: &'static [PlayerData], key: &'static [u32]) -> bool {
        if key.is_empty() || forms.len() != FORMS + key.len() || forms.len() > u16::MAX as usize {
            return false;
        }
        if (0..FORMS).any(|f| forms[f] != *form_at(self, f)) || key.windows(2).any(|w| w[0] >= w[1]) {
            return false;
        }
        let v = Variants { forms, key };
        let mut n = 0;
        let mut ok = true;
        self.each_variant(&mut |b, c, p| {
            n += 1;
            ok &= v.find(b, c).is_some_and(|f| forms[f] == p);
        });
        if !ok || n != key.len() {
            return false;
        }
        self.var = Some(v);
        true
    }

    /// The table `t` of a match that raises `raise`, stored by `keep` (which keeps it for the
    /// life of the process: the bridge leaks it; a fast-alone game would keep it in its own
    /// arena). (m37 r18) A raise makes no table: the position holds the cell
    /// ([`Players::add`]). `None`: `raise` is not valid.
    pub fn build(t: &Table, raise: &Raise, keep: &mut dyn FnMut(TableX) -> &'static TableX) -> Option<&'static TableX> {
        if !raise.valid() {
            return None;
        }
        let mut x = TableX::plain(*t);
        x.raise = *raise;
        Some(keep(x))
    }
}

/// Every player with no stats and no skills, in a match that raises nobody.
pub static BLANK: TableX = TableX::plain([PlayerData::EMPTY; SLOTS]);

/// The players a position reads: the match's table, and what changed in play that the position
/// holds itself (m37 r18, the strict split): the raise cells. A raise no longer moves the
/// position to another table: the raised candidate is read from the table's raise candidates
/// through the cell ([`Players::add`]).
#[cfg(not(test))]
#[derive(Clone, Copy)]
pub struct Players {
    x: &'static TableX,
    /// (step 4) The forms the position reads: the table's variant forms ([`Variants`]) when it
    /// holds any, else the table's own [`FORMS`] (from its start). Set with `x`, never apart.
    /// (Step 5) Or the table's store with the forms the pre-game appended ([`set_append`]): a
    /// prefix of it, which never changes.
    fb: &'static [PlayerData],
    /// (step 5) The key ([`vkey`]) of each form past the table's [`FORMS`], in their order:
    /// `fb.len() == FORMS + vk.len()`. The first ones are the table's [`Variants`] (sorted).
    vk: &'static [u32],
    /// (step 7) The virtual bases the position reads ([`VBASE`]), a prefix of the store's: per
    /// virtual base its form's index in `fb` (bits 0 to 15) and its [`origin`] (bits 16 to 31).
    vb: &'static [u32],
    /// (step 3a) Per slot the form it reads, an index into `fb`: its own player ([`IDENT`]), a
    /// raised candidate, a frog, (step 4) or a variant with the slot's grants. Always below
    /// `fb.len()`: one setter writes it, checked.
    form: [u16; SLOTS],
    /// The candidate each team's raise slot holds: 0 none, else the candidate's index + 1.
    cell: [u8; 2],
    /// (step 7) Each team's raise slot ([`Raise::slot`] at the start; a hire or a rookie moves
    /// it to the team's first slot after its players, [`Players::set_raise_slot`]).
    rslot: [u8; 2],
    /// (step 3b) The zap entries in their order (`Game::zapped_players`): the slot ([`NO_SLOT`]:
    /// free, the free ones last) and the form the unzap puts back (`zf`, the slot's form before
    /// the zap: his own player, a raised candidate, or the frog for a frog zapped again). (Step
    /// 4) `zf` holds base forms ([`FORMS`], no grant): the grants are put on again by the unzap.
    zq: [u8; ZAP_HELD],
    zf: [u16; ZAP_HELD],
    /// (step 4) The grant list, the position's: the tracked skill enhancement a player holds (at
    /// most one: it ends with its activation), then the Wisdom of the White Dwarf grant (at most
    /// one: it ends with the turn). Both may be held at once, by two players or by one. Each
    /// holder's slot reads the variant form of his base form with his grants.
    grant: Option<Grant>,
    wisdom: Option<Grant>,
}

/// The forms a position reads in `table` ([`Players`]' `fb`).
#[inline]
const fn forms_of(table: &'static TableX) -> &'static [PlayerData] {
    match &table.var {
        Some(v) => v.forms,
        // SAFETY: the `FORMS` players lie one after the other from the start of the `repr(C)`
        // table (asserted at compile time above), and the pointer is derived from the whole
        // table, which lives as long as the process.
        None => unsafe { core::slice::from_raw_parts(table as *const TableX as *const PlayerData, FORMS) },
    }
}

/// The keys of the table's variants ([`Players`]' `vk`).
#[inline]
const fn keys_of(table: &'static TableX) -> &'static [u32] {
    match &table.var {
        Some(v) => v.key,
        None => &[],
    }
}

/// The grant row of a base form: a table player's own form or his frog's (the only base forms
/// a grant is made to), (step 7) or a virtual base's or its frog's.
#[inline]
const fn grant_base(f: usize) -> bool {
    f < SLOTS || (f >= FROG_FORM && f < FROG_FORM + SLOTS) || f >= VBASE
}

/// (m37 r18 step 5, step 7 for any base form) The variant forms of base form `b` (a table
/// player or a virtual base) whose player is `root` and whose known frog is `frog` (EMPTY: not
/// known), with the temporaries `t` ([`temp::apply`] on both), each as its base form, its grant
/// code and the player: with `t` not 0 his own form and his frog's with them first (code 0);
/// then his tracked grant and, on a granter's team (`granter`), his and his frog's Wisdom
/// grants ([`TableX::each_variant`]). `false`: a code the fast core cannot give him (an empty
/// slot with temporaries, `temp::apply` refused).
pub fn base_variants(b: usize, root: &PlayerData, frog: &PlayerData, t: u16, granter: bool, out: &mut dyn FnMut(usize, u8, PlayerData)) -> bool {
    if *root == PlayerData::EMPTY {
        return t == 0;
    }
    let fb = frog_base_of(b);
    let Some(p) = temp::apply(root, t) else { return false };
    let f = match *frog {
        q if q == PlayerData::EMPTY => None,
        q => temp::apply(&q, t),
    };
    if t != 0 {
        out(b, 0, p);
        if let Some(q) = f {
            out(fb, 0, q);
        }
    }
    let tracked = only_tracked(&p).and_then(|k| tracked_enhancement(&p, k));
    if let Some(q) = tracked {
        out(b, vcode(true, None), q);
    }
    if !granter {
        return true;
    }
    for (k, w) in WISDOM_SKILLS.iter().enumerate() {
        if !p.has_skill(*w) {
            out(b, vcode(false, Some(k)), wisdom_enhancement(&p, *w));
            if let Some(q) = tracked {
                out(b, vcode(true, Some(k)), wisdom_enhancement(&q, *w));
            }
        }
    }
    if let Some(q) = f {
        for (k, w) in WISDOM_SKILLS.iter().enumerate() {
            if !q.has_skill(*w) {
                out(fb, vcode(false, Some(k)), wisdom_enhancement(&q, *w));
            }
        }
    }
    true
}

/// A mercenary's extra skill (`Player::add_skill`: nothing when he has it, else the skill
/// without a value). `None`: a skill whose valueless form the fast core does not read as the
/// engine's conversion does (Animosity: "all"; Loner: its value). (`buy_inducements::merc_skill`
/// until m37 r18 step 7.)
pub fn merc_skill(p: &PlayerData, k: crate::enums::SkillId) -> Option<PlayerData> {
    use crate::enums::SkillId;
    if p.has_skill(k) {
        return Some(*p);
    }
    if matches!(k, SkillId::Animosity | SkillId::Loner) {
        return None;
    }
    let mut d = *p;
    let mut skills = *d.skills();
    skills.insert(k);
    d.set_skills(skills);
    Some(d)
}

/// (step 7) [`Players::base_desc`]: a virtual base, by its origin.
pub const DESC_VIRTUAL: u32 = 1 << 16;
/// [`Players::base_desc`]: the virtual base's frog.
pub const DESC_FROG: u32 = 1 << 17;

/// (step 7) Whether base form `b` is a frog's: a table frog, or a virtual base's frog.
#[inline]
pub const fn frog_base(b: usize) -> bool {
    is_frog(b) || b & VFROG != 0
}

/// (step 7) The base form of the frog of base form `b` (a frog's own for a frog).
#[inline]
pub const fn frog_base_of(b: usize) -> usize {
    if b >= VBASE {
        b | VFROG
    } else {
        frog_of(b)
    }
}

/// (step 7) Whether base form `b` is a player's own (a table player or a virtual base), not a
/// raise candidate or a frog.
#[inline]
pub const fn own_base(b: usize) -> bool {
    b < CAND_FORM || (b >= VBASE && b < VFROG)
}

#[cfg(not(test))]
impl Players {
    /// The players of a table that lives as long as the process.
    #[inline]
    pub const fn shared(table: &'static TableX) -> Players {
        Players {
            x: table,
            fb: forms_of(table),
            vk: keys_of(table),
            vb: &[],
            form: IDENT,
            cell: [0; 2],
            rslot: table.raise.slot,
            zq: [NO_SLOT; ZAP_HELD],
            zf: [0; ZAP_HELD],
            grant: None,
            wisdom: None,
        }
    }

    /// The form at `f` of the position's forms (a form out of range reads the first: never
    /// reached, every writer checks).
    #[inline]
    fn at(&self, f: usize) -> &PlayerData {
        self.fb.get(f).unwrap_or(&self.fb[0])
    }

    /// The number of forms the position reads: the table's [`FORMS`] and its variant forms.
    #[inline]
    pub fn forms(&self) -> usize {
        self.fb.len()
    }

    /// The key ([`vkey`]) of form `f`: its own index for a form of the table, else the
    /// variant's.
    #[inline]
    fn key_of(&self, f: usize) -> u32 {
        if f < FORMS {
            f as u32
        } else {
            self.vk.get(f - FORMS).copied().unwrap_or(0)
        }
    }

    /// The base form of form `f`: the variant's base form ([`Variants`]), else `f` itself.
    #[inline]
    fn base_of(&self, f: usize) -> usize {
        (self.key_of(f) & 0xFFF) as usize
    }

    /// The slot's base form (his form without his grants and temporaries).
    #[inline]
    fn base(&self, s: usize) -> usize {
        self.base_of(self.form[s] as usize)
    }

    /// (step 5) The slot's key ([`vkey`]: his base form, his grants' code and his temporaries),
    /// what the state hash reads of him (never the index of an appended form, which depends on
    /// the order other games appended in).
    #[inline]
    pub fn key(&self, slot: usize) -> u32 {
        self.key_of(self.form[slot] as usize)
    }

    /// (step 5) The temporaries of the slot's player ([`temp`] code): the prayers' enhancements
    /// and the skill Intensive Training gave, the position's. A frog keeps his original's.
    #[inline]
    pub fn temps(&self, slot: Slot) -> u16 {
        let s = slot as usize;
        if s >= SLOTS {
            return 0;
        }
        (self.key(s) >> 16) as u16
    }

    /// (step 5) The temporaries of every slot, as the codec writes them.
    pub fn temps_all(&self) -> [u16; SLOTS] {
        let mut t = [0u16; SLOTS];
        for (s, v) in t.iter_mut().enumerate() {
            *v = self.temps(s as Slot);
        }
        t
    }

    /// The form of key `k` among the position's forms: the table's variants by halving, then
    /// the forms the pre-game appended (few) one by one.
    #[inline]
    fn find(&self, k: u32) -> Option<usize> {
        let n0 = keys_of(self.x).len().min(self.vk.len());
        if let Ok(i) = self.vk[..n0].binary_search(&k) {
            return Some(FORMS + i);
        }
        self.vk[n0..].iter().position(|x| *x == k).map(|i| FORMS + n0 + i)
    }

    /// The grant code ([`vcode`]) of the grants the slot holds.
    #[inline]
    fn code(&self, s: usize) -> u8 {
        let tracked = self.grant.is_some_and(|g| g.slot as usize == s);
        let w = self.wisdom.filter(|w| w.slot as usize == s).and_then(|w| wisdom_index(w.skill));
        vcode(tracked, w)
    }

    /// The form of base form `base` with the grants of `code` and the temporaries `t`, when the
    /// position's forms hold it.
    #[inline]
    fn variant(&self, base: usize, code: u8, t: u16) -> Option<usize> {
        if code == 0 && t == 0 {
            return self.vform(base);
        }
        if !grant_base(base) {
            return None;
        }
        self.find(vkey(base, code, t))
    }

    /// (step 7) The form of base form `b` itself (no grant, no temporaries): a table form is its
    /// own, a virtual base's is its entry's, a virtual frog's is found by its key.
    #[inline]
    fn vform(&self, b: usize) -> Option<usize> {
        if b < FORMS {
            Some(b)
        } else if b < VFROG {
            self.vb.get(b - VBASE).map(|e| (*e & 0xFFFF) as usize)
        } else {
            self.find(vkey(b, 0, 0))
        }
    }

    /// (step 7) The origin ([`origin`]) of base form `b` (a frog's: his original's); 0 for a
    /// form of the table.
    #[inline]
    fn origin_of(&self, b: usize) -> u16 {
        if b < VBASE {
            0
        } else {
            self.vb.get((b & !VFROG) - VBASE).map_or(0, |e| (*e >> 16) as u16)
        }
    }

    /// (step 7) The player of an own base form `b` (no grant, no temporaries) and his known
    /// frog's (EMPTY: not known), as [`base_variants`] reads them.
    fn root_and_frog(&self, b: usize) -> Option<(PlayerData, PlayerData)> {
        if b < SLOTS {
            Some((self.x.t[b], self.x.raise.frogs[b]))
        } else if (VBASE..VFROG).contains(&b) {
            let root = *self.at(self.vform(b)?);
            let frog = self.vform(b | VFROG).map_or(PlayerData::EMPTY, |f| *self.at(f));
            Some((root, frog))
        } else {
            None
        }
    }

    /// (step 7) The store holds `new` (and the virtual base `vbase`): the position reads the
    /// store's forms from now on (a longer prefix: every form it read stays). `false`, nothing
    /// changed: no store, or it did not make them.
    fn append(&mut self, new: &[(u32, PlayerData)], vbase: Option<(u16, PlayerData)>) -> bool {
        let Some(f) = APPEND.get() else { return false };
        let Some((fb, vk, vb)) = f(self.x, self.fb, self.vk, self.vb, new, vbase) else { return false };
        // The store's forms go on from the position's (they are a prefix): every form the
        // position reads stays as it was.
        if fb.len() != FORMS + vk.len()
            || fb.len() < self.fb.len()
            || fb.len() > u16::MAX as usize
            || vk[..self.vk.len()] != *self.vk
            || vb.len() < self.vb.len()
            || vb.len() > VFROG - VBASE
            || vb[..self.vb.len()] != *self.vb
        {
            return false;
        }
        self.fb = fb;
        self.vk = vk;
        self.vb = vb;
        true
    }

    /// (step 7) The forms `buf` (each its key and player) are among the position's, appended
    /// where they are not; each checked. `false`, nothing changed: not made, or a form held
    /// with another player.
    fn hold(&mut self, buf: &[(u32, PlayerData)]) -> bool {
        let mut p = *self;
        if buf.iter().any(|(k, _)| p.find(*k).is_none()) && !p.append(buf, None) {
            return false;
        }
        if buf.iter().any(|(k, d)| p.find(*k).map(|f| &p.fb[f]) != Some(d)) {
            return false;
        }
        *self = p;
        true
    }

    /// (step 7) Whether a player of the slot's team as the position reads them can grant
    /// (`CAN_GRANT_SKILLS_TO_TEAM_MATES`), or the table's raise candidates of the team hold one.
    fn granter(&self, team: usize) -> bool {
        let can = crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        self.x.granters()[team] || (team * TEAM_SLOTS..(team + 1) * TEAM_SLOTS).any(|i| self[i].has_prop(can))
    }

    /// (step 7) The variant forms of the slot's player with his temporaries `t` (his own base
    /// form: a table player or a virtual base), held ([`Players::hold`]). `false`: not his own
    /// player, or not made.
    fn hold_slot(&mut self, s: usize, t: u16) -> bool {
        let b = self.base(s);
        if !own_base(b) {
            return false;
        }
        // A table player the table holds with temporaries takes none more (the conversion's).
        if b < SLOTS && t != 0 && self.x.raise.temps[b] != 0 && self.x.t[b] != PlayerData::EMPTY {
            return false;
        }
        let Some((root, frog)) = self.root_and_frog(b) else { return false };
        let mut buf = [(0u32, PlayerData::EMPTY); SLOT_VARIANTS];
        let (mut n, mut over) = (0, false);
        let granter = self.granter(s / TEAM_SLOTS);
        let ok = base_variants(b, &root, &frog, t, granter, &mut |bb, c, d| {
            if n < SLOT_VARIANTS {
                buf[n] = (vkey(bb, c, t), d);
                n += 1;
            } else {
                over = true;
            }
        });
        ok && !over && self.hold(&buf[..n])
    }

    /// The slot reads base form `base` with the grants he holds and his temporaries. `false`,
    /// nothing changed: the position's forms hold no such variant.
    #[inline]
    fn show(&mut self, s: usize, base: usize) -> bool {
        match self.variant(base, self.code(s), self.temps(s as Slot)) {
            Some(f) => self.set_form(s as Slot, f),
            None => false,
        }
    }

    /// (m37 r18 step 5) The temporaries `code` are added to the slot's player (a prayer's
    /// enhancement, the skill Intensive Training gave): his form with them, and his frog's and
    /// his grants' with them, made in the table's store when it does not hold them yet
    /// ([`set_append`]; the pre-game only). The table stays. `false`, nothing changed: no store,
    /// a slot that does not read his own player, an enhancement he has already (a prayer bit
    /// twice, a second trained skill), or one the fast core cannot give him ([`temp::apply`]).
    pub fn add_temp(&mut self, slot: Slot, code: u16) -> bool {
        let s = slot as usize;
        if s >= SLOTS || code == 0 || !own_base(self.base(s)) {
            return false;
        }
        let old = self.temps(slot);
        if old & code & 0xFF != 0 || (old >> temp::TRAINED_SHIFT != 0 && code >> temp::TRAINED_SHIFT != 0) {
            return false;
        }
        self.give_temps(s, old | code)
    }

    /// (step 5) The slot's player reads his own form with the temporaries `t` (his grants
    /// kept), the forms appended where the position's do not hold them.
    fn give_temps(&mut self, s: usize, t: u16) -> bool {
        if s >= SLOTS || t == 0 || !own_base(self.base(s)) {
            return false;
        }
        let mut p = *self;
        let b = p.base(s);
        if !p.hold_slot(s, t) {
            return false;
        }
        let Some(f) = p.find(vkey(b, p.code(s), t)) else { return false };
        if !p.set_form(s as Slot, f) {
            return false;
        }
        *self = p;
        true
    }

    /// (step 5) The temporaries of every slot from outside (the conversion, the codec), on
    /// players that hold none ([`Players::add_temp`] per slot). `false`, nothing changed, as
    /// there.
    pub fn set_temps(&mut self, temps: &[u16; SLOTS]) -> bool {
        let mut p = *self;
        for (s, t) in temps.iter().enumerate() {
            if *t != 0 && (p.temps(s as Slot) != 0 || !p.give_temps(s, *t)) {
                return false;
            }
        }
        *self = p;
        true
    }

    /// The slot's player is neither the table's own nor his frog (a raised candidate, or his
    /// frog).
    #[inline]
    fn odd(&self, slot: Slot) -> bool {
        let s = slot as usize;
        s < SLOTS && {
            // (step 7) A raised candidate or his frog: a table player (his own or, after a
            // removal, a later slot's), a virtual base and their frogs take grants.
            let b = self.base(s);
            (CAND_FORM..FROG_FORM).contains(&b) || (FROG_FORM + CAND_FORM..FORMS).contains(&b)
        }
    }

    /// (step 3b) The wizard's zap of the slot's player (`Game::add_zapped_player`): an entry
    /// with his form, and the slot reads the frog of it (a frog zapped again stays the frog and
    /// takes a second entry). `false`, nothing changed: every entry taken ([`ZAP_HELD`]), a
    /// raised candidate (none is a zap target: refused), a frog the table does not know (his
    /// temporaries not known), (step 4) or a frog with his grants the table does not hold (a
    /// tracked holder: refused at the zap).
    pub fn zap(&mut self, slot: Slot) -> bool {
        let s = slot as usize;
        if s >= SLOTS || !self.temps_known(slot) {
            return false;
        }
        let Some(i) = self.zq.iter().position(|q| *q == NO_SLOT) else { return false };
        let b = self.base(s);
        let nb = frog_base_of(b);
        match self.vform(nb) {
            Some(f) if self.at(f) != &PlayerData::EMPTY => {}
            _ => return false,
        }
        if !self.show(s, nb) {
            return false;
        }
        self.zq[i] = slot;
        self.zf[i] = b as u16;
        true
    }

    /// (step 3b) The drive end's unzap (`Game::unzap_player` once per zapped player): per slot
    /// his first entry is put back (his form before that zap) and taken away; the entries kept
    /// (a frog zapped again keeps his second) move to the front in their order. Returns the
    /// slots put back and, among them, those who are a frog again (`Scalars::zapped`: the
    /// restored player's own flag).
    pub fn unzap_all(&mut self) -> (u64, u64) {
        let (mut done, mut frogs, mut kept) = (0u64, 0u64, 0);
        let (zq, zf) = (self.zq, self.zf);
        self.zq = [NO_SLOT; ZAP_HELD];
        self.zf = [0; ZAP_HELD];
        for i in 0..ZAP_HELD {
            let s = zq[i];
            if (s as usize) >= SLOTS {
                continue;
            }
            if done >> s & 1 == 0 {
                done |= 1u64 << s;
                let f = zf[i] as usize;
                // (step 4) With the slot's grants on again.
                let ok = self.show(s as usize, f);
                debug_assert!(ok, "a zap entry's form out of range");
                if frog_base(f) {
                    frogs |= 1u64 << s;
                }
            } else {
                self.zq[kept] = s;
                self.zf[kept] = zf[i];
                kept += 1;
            }
        }
        (done, frogs)
    }

    /// The number of zap entries held.
    pub fn zap_held(&self) -> usize {
        self.zq.iter().filter(|q| **q != NO_SLOT).count()
    }

    /// Whether the slot has a zap entry.
    pub fn has_zap_entry(&self, slot: Slot) -> bool {
        slot != NO_SLOT && self.zq.contains(&slot)
    }

    /// The bits (`Scalars::zapped` layout: a word per team) of the slots with a zap entry.
    pub fn zap_bits(&self) -> [u32; 2] {
        let mut b = [0u32; 2];
        for s in self.zq {
            if (s as usize) < SLOTS {
                b[s as usize / TEAM_SLOTS] |= 1 << (s as usize % TEAM_SLOTS);
            }
        }
        b
    }

    /// The slot's free jump skills' order ([`Raise::jump`]; a frog's: [`jump::FROG`]). (Step 5)
    /// A free jump skill Intensive Training gave him goes after the ones he lists
    /// ([`learned_jump`], as `Raise::with_learned` held it in a remade table).
    #[inline]
    pub fn jump(&self, slot: Slot) -> u8 {
        let s = slot as usize;
        if s >= SLOTS {
            return 0;
        }
        let b = self.base(s);
        if frog_base(b) {
            jump::FROG
        } else {
            // (step 7) A table player's own order (his slot's before a removal moved him); a
            // raised candidate reads his slot's; a hired player or a rookie lists the rule's.
            let j = if b < SLOTS {
                self.x.raise.jump[b]
            } else if b < FORMS {
                self.x.raise.jump[s]
            } else {
                0
            };
            match temp::trained(self.temps(slot)) {
                Some(k) if jump::field(k).is_some() => self.vform(b).map_or(j, |f| learned_jump(j, self.at(f), k)),
                _ => j,
            }
        }
    }

    /// Whether the slot's player's temporaries are known ([`Raise::temps_known`]; a frog's are
    /// his original's, known: his zap needed them). (Step 7) A hired player's and a rookie's:
    /// nothing temporary when he came, known.
    #[inline]
    pub fn temps_known(&self, slot: Slot) -> bool {
        let s = slot as usize;
        if s >= SLOTS {
            return false;
        }
        let b = self.base(s);
        frog_base(b)
            || if b < SLOTS {
                self.x.raise.temps_known(b as Slot)
            } else if b < FORMS {
                self.x.raise.temps_known(slot)
            } else {
                true
            }
    }

    /// (step 7) The slot's player's metadata as the table or his origin holds it: the normal
    /// skill categories (`Hires::categories_slots`), the Intensive Training count
    /// (`Hires::trainable_slots`), and the hire kind and name (`Hires::kind_slots`,
    /// `Hires::name_slots`). A table player's are his (a removal moves them with him), a raised
    /// candidate reads his slot's, a frog his original's, a hired player's and a rookie's their
    /// candidate's (a mercenary: no kind or name; with an extra skill the count the conversion
    /// worked out), the empty slot a removal leaves none.
    fn meta(&self, slot: Slot) -> (u16, u8, u8, u32) {
        let s = slot as usize;
        if s >= SLOTS {
            return (CATEGORIES_UNKNOWN, 0, 0, 0);
        }
        let h = &self.x.raise.hires;
        let mut b = self.base(s);
        if is_frog(b) {
            b -= FROG_FORM;
        }
        if b < SLOTS {
            return (h.categories_slots[b], h.trainable_slots[b], h.kind_slots[b], h.name_slots[b]);
        }
        if b < FORMS {
            return (h.categories_slots[s], h.trainable_slots[s], h.kind_slots[s], h.name_slots[s]);
        }
        let o = self.origin_of(b);
        let (t, c) = origin::team_cand(o);
        match o & origin::KIND {
            origin::HIRE if c < HIRE_CANDIDATES => {
                let merc = h.kind[t][c] == hire::MERCENARY;
                let trainable = match origin::extra(o) {
                    None => h.trainable[t][c],
                    Some(k) if h.merc_drop[t][c].has(k) => h.trainable[t][c].wrapping_sub(1),
                    Some(k) if h.merc_keep[t][c].has(k) => h.trainable[t][c],
                    Some(_) => TRAINABLE_UNKNOWN,
                };
                let (kind, name) = if merc { (0, 0) } else { (h.kind[t][c], h.name[t][c]) };
                (h.categories[t][c], trainable, kind, name)
            }
            origin::ROOKIE if c < ROOKIE_CANDIDATES => (h.rookie_categories[t][c], h.rookie_trainable[t][c], 0, 0),
            _ => (CATEGORIES_UNKNOWN, 0, 0, 0),
        }
    }

    /// (step 7) The virtual base of origin `o` ([`origin`]): its player made from the table's
    /// candidates (a hire's with the mercenary's extra skill, a rookie's, EMPTY), held in the
    /// store once per origin with his frog and the variants his slot `s` can reach. `None`, nothing
    /// changed: a candidate the table does not hold, or not made.
    fn vbase(&mut self, o: u16, s: usize) -> Option<usize> {
        let h = &self.x.raise.hires;
        let (t, c) = origin::team_cand(o);
        let d = match o & origin::KIND {
            origin::HIRE if c < HIRE_CANDIDATES => {
                let d = h.data[t][c];
                match origin::extra(o) {
                    Some(k) => merc_skill(&d, k).filter(|e| *e != d)?,
                    None => d,
                }
            }
            origin::ROOKIE if c < ROOKIE_CANDIDATES => h.rookie[t][c],
            origin::EMPTY if o == origin::EMPTY => PlayerData::EMPTY,
            _ => return None,
        };
        let mut p = *self;
        let found = |p: &Players| p.vb.iter().position(|e| (*e >> 16) as u16 == o).map(|i| VBASE + i);
        let v = match found(&p) {
            Some(v) => v,
            None => {
                if !p.append(&[], Some((o, d))) {
                    return None;
                }
                found(&p)?
            }
        };
        if p.vform(v).map(|f| p.fb[f]) != Some(d) {
            return None;
        }
        if d != PlayerData::EMPTY {
            // His frog (nothing temporary: he came with none).
            let q = frog(&d);
            if !p.hold(&[(vkey(v | VFROG, 0, 0), q)]) {
                return None;
            }
        }
        let _ = s;
        *self = p;
        Some(v)
    }

    /// (step 7) A hired player or a rookie joins the slot (empty, without grants or a zap
    /// entry: the pre-game): the slot reads the virtual base of origin `o` ([`origin`]), his
    /// variants held; a granter makes the variants of his team's players. `false`, nothing
    /// changed: a slot that is not free, a candidate the table does not hold, or not made.
    pub fn hire(&mut self, slot: Slot, o: u16) -> bool {
        let s = slot as usize;
        if s >= SLOTS || o & origin::KIND == origin::EMPTY || self[s] != PlayerData::EMPTY || self.has_zap_entry(slot) {
            return false;
        }
        if [self.grant, self.wisdom].iter().flatten().any(|g| g.slot == slot) {
            return false;
        }
        let team = s / TEAM_SLOTS;
        let was = self.granter(team);
        let mut p = *self;
        let Some(v) = p.vbase(o, s) else { return false };
        let Some(f) = p.vform(v) else { return false };
        if !p.set_form(slot, f) || !p.hold_slot(s, 0) {
            return false;
        }
        // A granter hired: every player of his team takes the Wisdom variants.
        if !was && p.granter(team) {
            for i in team * TEAM_SLOTS..(team + 1) * TEAM_SLOTS {
                if own_base(p.base(i)) && !p.hold_slot(i, p.temps(i as Slot)) {
                    return false;
                }
            }
        }
        *self = p;
        true
    }

    /// (step 7) The player of slot `s` leaves his team's list, whose players end before `end`
    /// (`players.retain`): each later slot reads the next one's player (his temporaries with
    /// him), the last the empty virtual base. `false`, nothing changed: out of range, a grant or
    /// a zap entry held (none in a pre-game), or not made.
    pub fn remove_shift(&mut self, slot: Slot, end: usize) -> bool {
        let s = slot as usize;
        if s >= end || end > SLOTS || (s / TEAM_SLOTS) != (end - 1) / TEAM_SLOTS {
            return false;
        }
        if self.grant.is_some() || self.wisdom.is_some() || self.zq.iter().any(|q| *q != NO_SLOT) {
            return false;
        }
        let mut p = *self;
        let Some(v) = p.vbase(origin::EMPTY, end - 1) else { return false };
        let Some(f) = p.vform(v) else { return false };
        let mut k = s;
        while k + 1 < end {
            p.form[k] = p.form[k + 1];
            k += 1;
        }
        if !p.set_form((end - 1) as Slot, f) {
            return false;
        }
        *self = p;
        true
    }

    /// (step 7) Each team's raise slot ([`Raise::slot`] at the start).
    #[inline]
    pub fn raise_slot(&self, team: usize) -> Slot {
        self.rslot[team & 1]
    }

    /// (step 7) Team `team`'s raise slot becomes `slot` (a hire or a rookie moved the team's
    /// end): `false`, nothing changed: the team raised already, or a slot of the other team.
    pub fn set_raise_slot(&mut self, team: usize, slot: Slot) -> bool {
        if team >= 2 || self.cell[team] != 0 || (slot as usize) / TEAM_SLOTS != team {
            return false;
        }
        self.rslot[team] = slot;
        true
    }

    /// (step 7) The slot's player's normal skill categories (`Hires::categories_slots`).
    #[inline]
    pub fn categories(&self, slot: Slot) -> u16 {
        self.meta(slot).0
    }

    /// (step 7) The slot's player's Intensive Training count (`Hires::trainable_slots`).
    #[inline]
    pub fn trainable(&self, slot: Slot) -> u8 {
        self.meta(slot).1
    }

    /// (step 7) The slot's player's hire kind (`Hires::kind_slots`: 0 none or a mercenary).
    #[inline]
    pub fn hire_kind(&self, slot: Slot) -> u8 {
        self.meta(slot).2
    }

    /// (step 7) The slot's player's hire name (`Hires::name_slots`).
    #[inline]
    pub fn hire_name(&self, slot: Slot) -> u32 {
        self.meta(slot).3
    }

    /// (step 3b) The conversion's zapped players: per engine list entry the slot and whether
    /// the player it puts back is a frog (a frog zapped again), the table holding each zapped
    /// player's original; `frogs`: the slots whose player is a frog now. `false`, nothing
    /// changed: more entries than [`ZAP_HELD`], a slot out of range, or a frog the table does
    /// not know.
    pub fn with_zaps(&mut self, entries: &[(Slot, bool)], frogs: u64) -> bool {
        if entries.len() > ZAP_HELD {
            return false;
        }
        let mut p = *self;
        for (i, (s, back_frog)) in entries.iter().enumerate() {
            let su = *s as usize;
            if su >= SLOTS {
                return false;
            }
            p.zq[i] = *s;
            p.zf[i] = (if *back_frog { FROG_FORM + su } else { su }) as u16;
        }
        for s in 0..SLOTS {
            if frogs >> s & 1 != 0 && (raw_frog_unknown(p.x, s) || !p.show(s, FROG_FORM + s)) {
                return false;
            }
        }
        *self = p;
        true
    }

    /// The canonical part of the position's players besides the table: the raise cells, the
    /// form per slot (step 4: with the slot's grants, so the table and the grant list tell it)
    /// and the zap entries (equality and the state hash read these and the grants, never an
    /// address).
    #[inline]
    pub fn canon(&self) -> ([u8; 2], [u8; 2], &[u16; SLOTS], &[u8; ZAP_HELD], &[u16; ZAP_HELD]) {
        (self.cell, self.rslot, &self.form, &self.zq, &self.zf)
    }

    /// (step 7) The description of base form `b` that does not depend on the store's order (the
    /// codec's): a form of the table itself, else `DESC_VIRTUAL` with the virtual base's
    /// [`origin`] (and `DESC_FROG` for its frog).
    pub fn base_desc(&self, b: usize) -> u32 {
        if b < VBASE {
            b as u32
        } else {
            DESC_VIRTUAL | if b & VFROG != 0 { DESC_FROG } else { 0 } | self.origin_of(b) as u32
        }
    }

    /// (step 7) The base form a description names ([`Players::base_desc`]), the virtual base
    /// made where the position does not hold it. `None`: out of range, or not made.
    fn desc_base(&mut self, d: u32) -> Option<usize> {
        if d & DESC_VIRTUAL == 0 {
            return valid_form(d as usize).then_some(d as usize);
        }
        if d & !(DESC_VIRTUAL | DESC_FROG | 0xFFFF) != 0 {
            return None;
        }
        let v = self.vbase((d & 0xFFFF) as u16, 0)?;
        Some(if d & DESC_FROG != 0 { v | VFROG } else { v })
    }

    /// (step 4) The base form per slot (his form without his grants: [`FORMS`]; step 7: as
    /// [`Players::base_desc`] describes it), as the codec writes them ([`Players::set_state`]
    /// reads them back).
    pub fn base_forms(&self) -> [u32; SLOTS] {
        let mut b = [0u32; SLOTS];
        for (s, v) in b.iter_mut().enumerate() {
            *v = self.base_desc(self.base(s));
        }
        b
    }

    /// (step 7) The zap entries' forms as [`Players::base_desc`] describes them (0 for a free
    /// entry), as the codec writes them.
    pub fn zap_forms(&self) -> [u32; ZAP_HELD] {
        let mut z = [0u32; ZAP_HELD];
        for (i, v) in z.iter_mut().enumerate() {
            if self.zq[i] != NO_SLOT {
                *v = self.base_desc(self.zf[i] as usize);
            }
        }
        z
    }

    /// The table's players, as the table holds them (a slot reading another form is not
    /// patched: [`Players::to_table`] patches).
    #[inline]
    pub fn base_table(&self) -> &Table {
        &self.x.t
    }

    /// (step 3b) The canonical part ([`Players::canon`]) read back from outside (the codec):
    /// every form checked ([`valid_form`], a slot reading another form than his own one the
    /// table knows), every zap entry a slot in range or free with a valid form, each raise cell
    /// at most the table's candidates. (Step 4) `form` holds the base forms
    /// ([`Players::base_forms`]); the grants are made on them as [`Players::set_grants`] makes
    /// them (a grant the table holds no variant for is refused). (Step 5) `temps` the
    /// temporaries per slot ([`Players::set_temps`]: on his own form, then his base form with
    /// them). `false`, nothing changed, for anything out of range. Made on players without
    /// grants or temporaries ([`Players::shared`]).
    /// (Step 7) `form` and `zf` as [`Players::base_desc`] describes them (virtual bases made from
    /// their origins), `rslot` the raise slots.
    #[allow(clippy::too_many_arguments)]
    pub fn set_state(
        &mut self,
        cell: [u8; 2],
        rslot: [u8; 2],
        form: &[u32; SLOTS],
        temps: &[u16; SLOTS],
        zq: &[u8; ZAP_HELD],
        zf: &[u32; ZAP_HELD],
        grant: Option<Grant>,
        wisdom: Option<Grant>,
    ) -> bool {
        let mut p = *self;
        if p.grant.is_some() || p.wisdom.is_some() || p.form != IDENT {
            return false;
        }
        for t in 0..2 {
            if cell[t] as usize > self.x.raise.n[t] as usize || (rslot[t] != NO_SLOT && (rslot[t] as usize) / TEAM_SLOTS != t) {
                return false;
            }
        }
        for s in 0..SLOTS {
            let Some(b) = p.desc_base(form[s]) else { return false };
            // His own base form first (a frog's original), with his temporaries, then the frog.
            let own = if is_frog(b) {
                b - FROG_FORM
            } else {
                b & !VFROG
            };
            if own != s {
                match p.vform(own) {
                    Some(f) if p.at(f) != &PlayerData::EMPTY || own >= VBASE => {
                        if !p.set_form(s as Slot, f) {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            if temps[s] != 0 && !p.give_temps(s, temps[s]) {
                return false;
            }
            if own != b {
                // A frog the table or the store holds (not an empty slot's).
                match p.vform(b) {
                    Some(f) if p.at(f) != &PlayerData::EMPTY => {}
                    _ => return false,
                }
                if !p.show(s, b) {
                    return false;
                }
            }
        }
        let mut zfb = [0u16; ZAP_HELD];
        for i in 0..ZAP_HELD {
            let free_bad = zq[i] == NO_SLOT && zf[i] != 0;
            if free_bad || (zq[i] != NO_SLOT && (zq[i] as usize) >= SLOTS) {
                return false;
            }
            if zq[i] != NO_SLOT {
                let Some(b) = p.desc_base(zf[i]) else { return false };
                zfb[i] = b as u16;
            }
        }
        if !p.set_grants(grant, wisdom) {
            return false;
        }
        p.cell = cell;
        p.rslot = rslot;
        p.zq = *zq;
        p.zf = zfb;
        *self = p;
        true
    }

    /// (step 4) The grant list from outside (the conversion, the codec), on players without
    /// one: the tracked skill enhancement (its player's one tracked skill, on his own form) and
    /// the Wisdom grant (as [`Players::keep_wisdom`]: no granter asked for). `false`, nothing
    /// changed: a grant the table holds no variant for.
    pub fn set_grants(&mut self, grant: Option<Grant>, wisdom: Option<Grant>) -> bool {
        if self.grant.is_some() || self.wisdom.is_some() {
            return false;
        }
        let mut p = *self;
        if let Some(g) = grant {
            if !p.grant_tracked(g.slot) || p.grant != Some(g) {
                return false;
            }
        }
        if let Some(w) = wisdom {
            if !p.keep_wisdom(w) {
                return false;
            }
        }
        *self = p;
        true
    }

    /// The slot's tracked skill enhancement is made (`add_skill_enhancement`): his one tracked
    /// skill ([`TRACKED`]), the slot reads the variant with it. `false`, nothing changed: one is
    /// held, no tracked skill (several, a frog), or the slot holds a raised candidate (no
    /// tracked skill: only stars hold one).
    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        let s = slot as usize;
        if s >= SLOTS || self.grant.is_some() || !own_base(self.base(s)) {
            return false;
        }
        let Some(skill) = only_tracked(&self[s]) else { return false };
        let mut p = *self;
        p.grant = Some(Grant { slot, skill });
        if !p.show(s, self.base(s)) {
            return false;
        }
        *self = p;
        true
    }

    /// The Wisdom grant of `WISDOM_SKILLS[k]` to the slot's player is made: a player of his team
    /// as the position reads them can grant, and he lacks the skill. `false` as for
    /// [`Players::grant_tracked`] (a raised candidate: refused, the change is then unported).
    pub fn grant_wisdom(&mut self, slot: Slot, k: usize) -> bool {
        let s = slot as usize;
        if s >= SLOTS || k >= WISDOM_SKILLS.len() {
            return false;
        }
        let team = s / TEAM_SLOTS;
        let can = crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        if !(team * TEAM_SLOTS..(team + 1) * TEAM_SLOTS).any(|i| self[i].has_prop(can)) {
            return false;
        }
        self.keep_wisdom(Grant { slot, skill: WISDOM_SKILLS[k] })
    }

    /// (m37 round 11) The Wisdom grant `w`, made before, is made again (a remade table: no
    /// granter asked for). `false`, nothing changed: one is held, a skill Wisdom does not grant,
    /// an empty slot, a player who has the skill, a raised candidate, or no such variant.
    pub fn keep_wisdom(&mut self, w: Grant) -> bool {
        let s = w.slot as usize;
        if s >= SLOTS || self.wisdom.is_some() || self.odd(w.slot) || wisdom_index(w.skill).is_none() {
            return false;
        }
        let d = &self[s];
        if *d == PlayerData::EMPTY || d.has_skill(w.skill) {
            return false;
        }
        let mut p = *self;
        p.wisdom = Some(w);
        if !p.show(s, self.base(s)) {
            return false;
        }
        *self = p;
        true
    }

    /// The Wisdom grant a player holds.
    #[inline]
    pub fn wisdom(&self) -> Option<Grant> {
        self.wisdom
    }

    /// The Wisdom grant is taken away (`remove_enhancements(WISDOM_SOURCE)`): his slot reads
    /// his form without it. `false`: there is none.
    pub fn unwisdom(&mut self) -> bool {
        let Some(w) = self.wisdom else { return false };
        let s = w.slot as usize;
        let mut p = *self;
        p.wisdom = None;
        if !p.show(s, self.base(s)) {
            return false;
        }
        *self = p;
        true
    }

    /// The player of the Wisdom grant's slot without it (his form, a frog's too, with the
    /// tracked grant when he holds it).
    #[inline]
    pub fn wisdom_base_player(&self) -> Option<&PlayerData> {
        let s = self.wisdom?.slot as usize;
        let f = self.variant(self.base(s), self.code(s) & 1, self.temps(s as Slot))?;
        Some(self.at(f))
    }

    /// Which table the position reads, for the state hash: the table's address. A table lives
    /// as long as the process and whoever makes tables keeps one per content
    /// (the bridge's and the standalone start's `shared_players`). (m37 r18 step 7) A game keeps
    /// its table from its start to its end: what changes in it is the position's (the forms per
    /// slot, the grants, the zaps, the raise cells and slots).
    #[inline]
    pub fn identity(&self) -> u64 {
        self.x as *const TableX as usize as u64
    }

    /// The raise candidates of the match.
    #[inline]
    pub fn raise(&self) -> &Raise {
        &self.x.raise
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
        let slot = self.rslot[team];
        if (slot as usize) >= SLOTS || [self.grant, self.wisdom].iter().flatten().any(|g| g.slot == slot) {
            return false;
        }
        if !self.set_form(slot, CAND_FORM + team * RAISE_CANDIDATES + choice) {
            return false;
        }
        self.cell[team] = choice as u8 + 1;
        true
    }

    /// The one writer of a slot's form: `false` (nothing changed) for a slot or a form out of
    /// range (the position's forms: the table's [`FORMS`], or its [`Variants`]).
    fn set_form(&mut self, slot: Slot, f: usize) -> bool {
        debug_assert!(f < self.fb.len() && (slot as usize) < SLOTS, "a form out of range");
        if f >= self.fb.len() || (slot as usize) >= SLOTS {
            return false;
        }
        self.form[slot as usize] = f as u16;
        true
    }

    /// The tracked skill enhancement a player holds ([`Grant`]).
    #[inline]
    pub fn grant(&self) -> Option<Grant> {
        self.grant
    }

    /// The player of the grant's slot without the enhancement (with the Wisdom grant when he
    /// holds it).
    #[inline]
    pub fn base_player(&self) -> Option<&PlayerData> {
        let s = self.grant?.slot as usize;
        let f = self.variant(self.base(s), self.code(s) & !1, self.temps(s as Slot))?;
        Some(self.at(f))
    }

    /// The enhancement is taken away (`remove_enhancements(skill name)`): his slot reads his
    /// form without it. `false`: there is none (nothing changed).
    pub fn ungrant(&mut self) -> bool {
        let Some(g) = self.grant else { return false };
        let s = g.slot as usize;
        let mut p = *self;
        p.grant = None;
        if !p.show(s, self.base(s)) {
            return false;
        }
        *self = p;
        true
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
        // Branch-free: the slot's form among the position's forms. A form out of range reads
        // the first (never reached: the one setter checks).
        let f = self.form[slot] as usize;
        debug_assert!(f < self.fb.len(), "a form out of range");
        let f = if f < self.fb.len() { f } else { 0 };
        // SAFETY: `f < fb.len()`.
        unsafe { self.fb.get_unchecked(f) }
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
        core::ptr::eq(self.x, o.x) && self.canon() == o.canon() && self.grant == o.grant && self.wisdom == o.wisdom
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
        let code = self.jump(slot);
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
        // (step 5) The position's temporaries.
        let trained = self.temps(slot) >> temp::TRAINED_SHIFT;
        let rank = |k: crate::enums::SkillId| {
            order.iter().position(|x| *x == k).map(|i| if trained == k as u16 + 1 { i + order.len() } else { i })
        };
        let ia = rank(a)?;
        let ib = rank(b)?;
        Some(ia < ib)
    }
}

/// (m37 r14, step 5) The [`Raise::jump`] code of a player `p` (his data before learning, held
/// with the code `code`) who learned the free jump skill `k`: `k` after the ones he lists (a
/// temporary skill last); 0 where that is the rule's order. Another skill leaves `code`.
pub fn learned_jump(code: u8, p: &PlayerData, k: crate::enums::SkillId) -> u8 {
    if jump::field(k).is_none() {
        return code;
    }
    let before = if code != 0 { code } else { jump::of_list(JUMP_ORDER.iter().copied().filter(|x| p.has_skill(*x))) };
    let after = jump::append(before, k);
    if after == jump::canonical(after) {
        0
    } else {
        after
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
    /// (step 4) Grants are made ([`Players::with_own_grants`]: as the shared table's variants).
    granting: bool,
    /// (step 3b) As the shared table's: per slot the form (its own, or [`FROG_FORM`] + slot
    /// for a frog: the test table holds the frog), the zap entries, and per entry the player the
    /// unzap writes back.
    form: [u16; SLOTS],
    zq: [u8; ZAP_HELD],
    zf: [u16; ZAP_HELD],
    zorig: [PlayerData; ZAP_HELD],
}

#[cfg(test)]
impl Players {
    /// As the shared table's: the test table's player becomes the frog (`special_effect::
    /// zapped` with his temporaries); the Wisdom grant on him stays on the frog, the original
    /// held is without it.
    pub fn zap(&mut self, slot: Slot) -> bool {
        let s = slot as usize;
        if s >= SLOTS || !self.temps_known(slot) || self.grant.is_some() {
            return false;
        }
        let Some(i) = self.zq.iter().position(|q| *q == NO_SLOT) else { return false };
        let regrant = self.wisdom.filter(|w| w.slot == slot);
        let mut p = *self;
        if regrant.is_some() && !p.unwisdom() {
            return false;
        }
        let orig = p.t[s];
        let Some(made) = temp::apply(&frog(&orig), p.raise.temps[s]) else { return false };
        p.zq[i] = slot;
        p.zf[i] = p.form[s];
        p.zorig[i] = orig;
        p.form[s] = (FROG_FORM + s) as u16;
        p.t[s] = made;
        if let Some(w) = regrant {
            if !p.keep_wisdom(w) {
                return false;
            }
        }
        *self = p;
        true
    }

    /// As the shared table's.
    pub fn unzap_all(&mut self) -> (u64, u64) {
        let (mut done, mut frogs, mut kept) = (0u64, 0u64, 0);
        let (zq, zf, zo) = (self.zq, self.zf, self.zorig);
        self.zq = [NO_SLOT; ZAP_HELD];
        self.zf = [0; ZAP_HELD];
        self.zorig = [PlayerData::EMPTY; ZAP_HELD];
        for i in 0..ZAP_HELD {
            let s = zq[i];
            if (s as usize) >= SLOTS {
                continue;
            }
            if done >> s & 1 == 0 {
                done |= 1u64 << s;
                self.t[s as usize] = zo[i];
                self.form[s as usize] = zf[i] as u16;
                if is_frog(zf[i] as usize) {
                    frogs |= 1u64 << s;
                }
            } else {
                self.zq[kept] = s;
                self.zf[kept] = zf[i];
                self.zorig[kept] = zo[i];
                kept += 1;
            }
        }
        (done, frogs)
    }

    pub fn zap_held(&self) -> usize {
        self.zq.iter().filter(|q| **q != NO_SLOT).count()
    }

    pub fn has_zap_entry(&self, slot: Slot) -> bool {
        slot != NO_SLOT && self.zq.contains(&slot)
    }

    pub fn zap_bits(&self) -> [u32; 2] {
        let mut b = [0u32; 2];
        for s in self.zq {
            if (s as usize) < SLOTS {
                b[s as usize / TEAM_SLOTS] |= 1 << (s as usize % TEAM_SLOTS);
            }
        }
        b
    }

    /// A test's look at zap entry `i`: its slot and the player the unzap writes back.
    pub fn zap_entry(&self, i: usize) -> (Slot, PlayerData) {
        (self.zq[i], self.zorig[i])
    }

    /// A test's zap entry (the player before the zap is `orig`, the test table holds the frog
    /// or, `back_frog`, the frog of a frog zapped again).
    pub fn set_zap_entry(&mut self, slot: Slot, orig: PlayerData, back_frog: bool) {
        let i = self.zq.iter().position(|q| *q == NO_SLOT).expect("a free zap entry");
        self.zq[i] = slot;
        self.zf[i] = (if back_frog { FROG_FORM } else { 0 } + slot as usize) as u16;
        self.zorig[i] = orig;
        self.form[slot as usize] = (FROG_FORM + slot as usize) as u16;
    }

    #[inline]
    pub fn jump(&self, slot: Slot) -> u8 {
        let s = slot as usize;
        if s >= SLOTS {
            0
        } else if is_frog(self.form[s] as usize) {
            jump::FROG
        } else {
            self.raise.jump[s]
        }
    }

    #[inline]
    pub fn temps_known(&self, slot: Slot) -> bool {
        let s = slot as usize;
        s < SLOTS && (is_frog(self.form[s] as usize) || self.raise.temps_known(slot))
    }

    /// As the shared table's: the slot's form (the test table holds his grants and temporaries
    /// itself).
    #[inline]
    pub fn key(&self, slot: usize) -> u32 {
        self.form[slot] as u32
    }

    /// As the shared table's: the test table's code ([`Raise::temps`], where known).
    #[inline]
    pub fn temps(&self, slot: Slot) -> u16 {
        if self.raise.temps_known(slot) {
            self.raise.temps[slot as usize]
        } else {
            0
        }
    }

    /// As the shared table's, made in the test table as a pre-game change made it before the
    /// split (the player with them, [`Raise::with_temp`], a learned jump skill's order
    /// [`Raise::with_learned`]); a Wisdom grant on him is taken again.
    pub fn add_temp(&mut self, slot: Slot, code: u16) -> bool {
        let s = slot as usize;
        if s >= SLOTS || code == 0 || is_frog(self.form[s] as usize) || self.grant.is_some_and(|g| g.slot == slot) {
            return false;
        }
        let old = self.temps(slot);
        if old & code & 0xFF != 0 || (old >> temp::TRAINED_SHIFT != 0 && code >> temp::TRAINED_SHIFT != 0) {
            return false;
        }
        let regrant = self.wisdom.filter(|w| w.slot == slot);
        let mut p = *self;
        if regrant.is_some() && !p.unwisdom() {
            return false;
        }
        let before = p.t[s];
        let Some(d) = temp::apply(&before, code) else { return false };
        p.raise = p.raise.with_temp(slot, code);
        if let Some(k) = temp::trained(code) {
            p.raise = p.raise.with_learned(slot, &before, k);
        }
        p.t[s] = d;
        if let Some(w) = regrant {
            if !p.keep_wisdom(w) {
                return false;
            }
        }
        *self = p;
        true
    }

    #[inline]
    pub fn canon(&self) -> ([u8; 2], [u8; 2], &[u16; SLOTS], &[u8; ZAP_HELD], &[u16; ZAP_HELD]) {
        (self.cell, self.raise.slot, &self.form, &self.zq, &self.zf)
    }

    #[inline]
    pub const fn shared(table: &'static TableX) -> Players {
        Players {
            t: table.t,
            raise: table.raise,
            cell: [0; 2],
            grant: None,
            wisdom: None,
            base: None,
            wbase: None,
            granting: false,
            form: IDENT,
            zq: [NO_SLOT; ZAP_HELD],
            zf: [0; ZAP_HELD],
            zorig: [PlayerData::EMPTY; ZAP_HELD],
        }
    }

    /// As the shared table's (a test table has no variant forms).
    pub fn forms(&self) -> usize {
        FORMS
    }

    /// A test position's players with grants made, as the shared table's variants make them
    /// (step 4: the grant list stays the position's).
    pub fn with_own_grants(&self) -> Players {
        let mut p = *self;
        p.granting = true;
        p
    }

    /// As the shared table's, made in place: the slot's player has one tracked skill; a Wisdom
    /// grant may be held.
    pub fn grant_tracked(&mut self, slot: Slot) -> bool {
        let s = slot as usize;
        if !self.granting || s >= SLOTS || self.grant.is_some() {
            return false;
        }
        let Some(k) = only_tracked(&self.t[s]) else { return false };
        let g = Grant { slot, skill: k };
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
        let s = slot as usize;
        if !self.granting || s >= SLOTS || k >= WISDOM_SKILLS.len() {
            return false;
        }
        let team = s / TEAM_SLOTS;
        let can = crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        if !(team * TEAM_SLOTS..(team + 1) * TEAM_SLOTS).any(|i| self.t[i].has_prop(can)) {
            return false;
        }
        self.keep_wisdom(Grant { slot, skill: WISDOM_SKILLS[k] })
    }

    /// As the shared table's, made in place; a tracked grant may be held.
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

    #[inline]
    pub fn cell(&self) -> [u8; 2] {
        self.cell
    }

    /// (step 7) As the shared table's: the test table's slot holds the player of origin `o`,
    /// his metadata written per slot (`Hires::*_slots`, nothing temporary: his `zap_plain` bit).
    pub fn hire(&mut self, slot: Slot, o: u16) -> bool {
        let s = slot as usize;
        if s >= SLOTS || o & origin::KIND == origin::EMPTY || self.t[s] != PlayerData::EMPTY || self.has_zap_entry(slot) {
            return false;
        }
        let h = self.raise.hires;
        let (t, c) = origin::team_cand(o);
        let (d, cats, trainable, kind, name) = match o & origin::KIND {
            origin::HIRE if c < HIRE_CANDIDATES => {
                let d0 = h.data[t][c];
                let d = match origin::extra(o) {
                    Some(k) => match merc_skill(&d0, k).filter(|e| *e != d0) {
                        Some(e) => e,
                        None => return false,
                    },
                    None => d0,
                };
                let trainable = match origin::extra(o) {
                    None => h.trainable[t][c],
                    Some(k) if h.merc_drop[t][c].has(k) => h.trainable[t][c].wrapping_sub(1),
                    Some(k) if h.merc_keep[t][c].has(k) => h.trainable[t][c],
                    Some(_) => TRAINABLE_UNKNOWN,
                };
                let merc = h.kind[t][c] == hire::MERCENARY;
                let (kind, name) = if merc { (0, 0) } else { (h.kind[t][c], h.name[t][c]) };
                (d, h.categories[t][c], trainable, kind, name)
            }
            origin::ROOKIE if c < ROOKIE_CANDIDATES => (h.rookie[t][c], h.rookie_categories[t][c], h.rookie_trainable[t][c], 0, 0),
            _ => return false,
        };
        self.t[s] = d;
        let hs = &mut self.raise.hires;
        hs.categories_slots[s] = cats;
        hs.trainable_slots[s] = trainable;
        hs.kind_slots[s] = kind;
        hs.name_slots[s] = name;
        self.raise.zap_plain |= 1u64 << s;
        self.raise.temps[s] = 0;
        self.raise.jump[s] = 0;
        self.form[s] = s as u16;
        true
    }

    /// (step 7) As the shared table's: the test table's later players and their per-slot
    /// metadata move down a slot, the last slot empty.
    pub fn remove_shift(&mut self, slot: Slot, end: usize) -> bool {
        let s = slot as usize;
        if s >= end || end > SLOTS || (s / TEAM_SLOTS) != (end - 1) / TEAM_SLOTS {
            return false;
        }
        if self.grant.is_some() || self.wisdom.is_some() || self.zq.iter().any(|q| *q != NO_SLOT) {
            return false;
        }
        let r = &mut self.raise;
        let mut k = s;
        while k + 1 < end {
            self.t[k] = self.t[k + 1];
            let h = &mut r.hires;
            h.trainable_slots[k] = h.trainable_slots[k + 1];
            h.categories_slots[k] = h.categories_slots[k + 1];
            h.kind_slots[k] = h.kind_slots[k + 1];
            h.name_slots[k] = h.name_slots[k + 1];
            let b = r.zap_plain >> (k + 1) & 1;
            r.zap_plain = r.zap_plain & !(1u64 << k) | b << k;
            r.temps[k] = r.temps[k + 1];
            r.jump[k] = r.jump[k + 1];
            self.form[k] = if is_frog(self.form[k + 1] as usize) { (FROG_FORM + k) as u16 } else { k as u16 };
            k += 1;
        }
        let e = end - 1;
        self.t[e] = PlayerData::EMPTY;
        let h = &mut r.hires;
        h.trainable_slots[e] = 0;
        h.categories_slots[e] = CATEGORIES_UNKNOWN;
        h.kind_slots[e] = 0;
        h.name_slots[e] = 0;
        r.zap_plain &= !(1u64 << e);
        r.temps[e] = 0;
        r.jump[e] = 0;
        self.form[e] = e as u16;
        true
    }

    #[inline]
    pub fn raise_slot(&self, team: usize) -> Slot {
        self.raise.slot[team & 1]
    }

    /// As the shared table's.
    pub fn set_raise_slot(&mut self, team: usize, slot: Slot) -> bool {
        if team >= 2 || self.cell[team] != 0 || (slot as usize) / TEAM_SLOTS != team {
            return false;
        }
        self.raise.slot[team] = slot;
        true
    }

    #[inline]
    pub fn categories(&self, slot: Slot) -> u16 {
        self.raise.hires.categories_slots.get(slot as usize).copied().unwrap_or(CATEGORIES_UNKNOWN)
    }

    #[inline]
    pub fn trainable(&self, slot: Slot) -> u8 {
        self.raise.hires.trainable_slots.get(slot as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub fn hire_kind(&self, slot: Slot) -> u8 {
        self.raise.hires.kind_slots.get(slot as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub fn hire_name(&self, slot: Slot) -> u32 {
        self.raise.hires.name_slots.get(slot as usize).copied().unwrap_or(0)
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
        let orig = pos.players[3];
        pos.players.set_zap_entry(3, orig, false);
        let mut r = *pos.players.raise();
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
        // (step 3b) Every frog form, one per non-frog form.
        for f in 0..FROG_FORMS {
            x.raise.frogs[f] = p(FROG_FORM + f);
        }
        for f in 0..FORMS {
            assert!(valid_form(f));
            let want = if f < CAND_FORM {
                x.t[f]
            } else if f < FROG_FORM {
                x.raise.cands[(f - CAND_FORM) / RAISE_CANDIDATES][(f - CAND_FORM) % RAISE_CANDIDATES]
            } else {
                x.raise.frogs[f - FROG_FORM]
            };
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

    /// (m37 r18 step 4) The variant forms a table's game can reach: none for a table without a
    /// tracked holder or a granter; a tracked holder's grant; with a granter, each team-mate's
    /// and each known frog's Wisdom grants of the skills he lacks (and the tracked one too for
    /// the holder), none for the other team. `set_variants` takes exactly them, sorted, after
    /// the table's own forms, and refuses anything else.
    #[test]
    fn a_table_holds_the_variants_its_game_can_reach() {
        use crate::enums::SkillId;
        let with = |p: PlayerData, k: SkillId| {
            let mut s = *p.skills();
            s.insert(k);
            let mut q = p;
            q.set_skills(s);
            q
        };
        let mut t = [PlayerData::EMPTY; SLOTS];
        t[0] = cand(6);
        t[1] = cand(5);
        let mut x = TableX::plain(t);
        x.fill_frogs();
        let mut n = 0;
        x.each_variant(&mut |_, _, _| n += 1);
        assert_eq!(n, 0);
        // A tracked holder: one variant.
        x.t[0] = with(cand(6), SkillId::Incorporeal);
        x.t[40] = cand(7);
        let mut all = std::vec::Vec::new();
        x.each_variant(&mut |b, c, p| all.push((b, c, p)));
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].0, all[0].1), (0, vcode(true, None)));
        assert!(all[0].2.has_prop(crate::props::prop::IGNORE_TACKLEZONES_WHEN_MOVING));
        // A granter on the home team (a player with Dauntless lacks it in no variant).
        let mut props = crate::props::PropSet::EMPTY;
        let q = crate::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        props.0[(q.0 >> 6) as usize] |= 1u64 << (q.0 & 63);
        x.t[2] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, props);
        x.t[1] = with(cand(5), SkillId::Dauntless);
        x.raise.zap_plain = !0;
        x.fill_frogs();
        let mut all = std::vec::Vec::new();
        x.each_variant(&mut |b, c, p| all.push((b, c, p)));
        // Slot 0: T, 4 W, 4 TW, 4 frog W; slot 1: 3 W, 4 frog W; slot 2: 4 W, 4 frog W; away: 0.
        assert_eq!(all.len(), 13 + 7 + 8);
        assert!(all.iter().all(|(b, _, _)| *b % FROG_FORM < TEAM_SLOTS));
        assert!(!all.iter().any(|(b, c, _)| *b == 1 && *c == vcode(false, Some(1))));
        let both = all.iter().find(|(b, c, _)| *b == 0 && *c == vcode(true, Some(0))).unwrap();
        assert!(both.2.has_skill(SkillId::BreakTackle) && both.2.wisdom_granted);
        let frog_w = all.iter().find(|(b, c, _)| *b == FROG_FORM + 2 && *c == vcode(false, Some(3))).unwrap();
        assert!(frog_w.2.has_skill(SkillId::SureFeet) && frog_w.2.has_skill(SkillId::Titchy));
        // `set_variants`: sorted, after the table's forms; anything else refused.
        all.sort_by_key(|(b, c, _)| vkey(*b, *c, 0));
        let mut forms: std::vec::Vec<PlayerData> = (0..FORMS).map(|f| *x.form(f)).collect();
        forms.extend(all.iter().map(|v| v.2));
        let key: std::vec::Vec<u32> = all.iter().map(|(b, c, _)| vkey(*b, *c, 0)).collect();
        let forms: &'static [PlayerData] = std::boxed::Box::leak(forms.into_boxed_slice());
        let key: &'static [u32] = std::boxed::Box::leak(key.into_boxed_slice());
        let mut y = x;
        assert!(!y.set_variants(forms, &key[1..]));
        assert!(!y.set_variants(&forms[1..], key));
        let mut shuffled = key.to_vec();
        shuffled.swap(0, 1);
        assert!(!y.set_variants(forms, std::boxed::Box::leak(shuffled.into_boxed_slice())));
        let mut wrong = forms.to_vec();
        wrong[FORMS + 2] = cand(9);
        assert!(!y.set_variants(std::boxed::Box::leak(wrong.into_boxed_slice()), key));
        assert!(y.var().is_none());
        assert!(y.set_variants(forms, key));
        let v = y.var().unwrap();
        assert_eq!(v.len(), FORMS + all.len());
        assert_eq!(v.find(0, vcode(true, None)), Some(FORMS + key.iter().position(|k| *k == vkey(0, 1, 0)).unwrap()));
        assert_eq!(v.find(40, vcode(false, Some(0))), None);
        // (step 5) A slot's variants with temporaries: his own form and his frog's first, then
        // his grants' with them; none for an empty slot, and none past what `temp::apply` gives.
        let mut with_t = std::vec::Vec::new();
        assert!(x.slot_variants(0, temp::STAB, true, &mut |b, c, p| with_t.push((b, c, p))));
        assert_eq!(with_t.len(), 2 + 13);
        assert_eq!((with_t[0].0, with_t[0].1, with_t[1].0), (0, 0, FROG_FORM));
        assert!(with_t.iter().all(|v| v.2.has_skill(SkillId::Stab)));
        assert!(!x.slot_variants(3, temp::STAB, true, &mut |_, _, _| {}));
        assert!(x.slot_variants(3, 0, true, &mut |_, _, _| {}));
        assert!(!x.slot_variants(0, 0xFF, true, &mut |_, _, _| {}));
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
