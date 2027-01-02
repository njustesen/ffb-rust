//! bb2025 `StepBuyInducements`: `ffb-engine/src/step/bb2025/start/step_buy_inducements.rs`.
//!
//! Ported: the answer at a dialog of the HOME or AWAY phase, the empty one (`act::BUY_NOTHING`)
//! and a purchase (`act::BUY_INDUCEMENTS`, `apply_purchase`): the command's set (one inducement
//! a type, the last of a repeated type) joins the team's set, which the fast core holds as what
//! the rules read of it ([`add_to_set`]), its cost (`inducementCosts`, [`Pregame::costs`]) plus
//! the hires' gold is the team's used gold, and the prayers leave the set as the team's prayers
//! bought. The hires (`add_star_players`, `add_staff`, `add_mercenaries`, [`hire_players`]): each
//! candidate (`players::Hires`, the player the engine's `Player::from_position` makes, a
//! mercenary with Loner and his extra skill) takes the team's next slot as a RESERVE in his box,
//! (m37 r18 step 7: the position's, `Players::hire`; the table stays); a star or staff member whose name a player of
//! that type on the other team has is, without `allowStarOnBothTeams` / `allowStaffOnBothTeams`,
//! removed from the other team instead (charged all the same), the slots of that team's later
//! players closing up. Then `execute_step` swaps to the team not asked yet (its gold, with the
//! other team's used gold, then its dialog when it can afford the cheapest inducement) or
//! leaves the step: the opening kick-off, the two AFTER_INDUCEMENTS_PURCHASED windows (the team
//! with the higher new team value first), RIOTOUS_ROOKIES and PRAYERS are pushed, a bought
//! Josef Bugman is replaced by Bugman's XXXXXX and Dwarfen Wisdom, Bribery and Corruption is
//! granted (one use, replacing a bought one: 12-26), and TV_HOME, TV_AWAY (team value + used gold), PRAYERS_BOUGHT_HOME and
//! PRAYERS_BOUGHT_AWAY are published.
//!
//! The step holds the used gold, the prayers bought and the Josef Bugman bought of both teams
//! outside its JSON (`USED_HOME`, `USED_AWAY`, the high bits of `PARALLEL`). At the first
//! dialog they are 0; the bridge enters a waiting step only there (`enter` refuses one whose
//! two gold fields are both set) and only with empty inducement sets, so each team's set holds
//! nothing but its own purchase and what the leave grants.
//!
//! `start` = `execute_step` in INIT (`init`, F12.27, `docs/fast/STANDALONE_START.md`), whole
//! when nothing has been bought yet (the only way the step starts):
//! - INDUCEMENTS off, or USE_PREDEFINED_INDUCEMENTS on: DONE, the leave (no gold is set);
//! - the team without petty cash (the overdog) is asked first: the away team when the home team
//!   has petty cash, the home team when the away team has; with equal team values and
//!   INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV on or free inducement cash above 0, the
//!   home team first, in parallel mode; otherwise DONE with both golds 0, the leave;
//! - `show_dialog` for that team (unlimited treasury; spending allowed when
//!   INDUCEMENTS_ALLOW_OVERDOG_SPENDING is on or the values are equal): its gold, and its
//!   dialog (the step waits) when it can afford the cheapest inducement, else `swap_team`.
//!
//! The options `init` reads that the position does not hold come with the entry: the
//! `INIT_*` bits of `Entry::phase`, set by the start sequence (`init_start_game::sequence`,
//! from [`init_bits`]) and cleared by `start` (no decision shows them).
//!
//! Unported: a hire of a team whose candidates are not held, of a position that is no candidate
//! or not hireable (`Hires::hireable`), into a full team, of a player that raises infected
//! players into a match where none did, of a mercenary skill
//! [`merc_skill`] refuses; a double hire whose removal meets an overlay entry, a used skill, a
//! chomp or the acting player among the slots that move, takes the match's last player that
//! raises infected players, or frees a slot of a full team that could raise; a hire the position cannot hold;
//! a `start` with a gold already set or a phase other than INIT; a
//! phase other than HOME or AWAY at a command; gold that is no whole thousand or does not fit
//! the payload word; a purchase of a count of 0 (the type joins the set without a use), of a
//! type whose cost is not held, of more than one Team Mascot or Weather Mage (the bridge
//! refuses those sets too), of a Josef Bugman with Bugman's XXXXXX or Dwarfen Wisdom, or of more than 15 prayers; a set the
//! held words cannot count.
//!
//! Not carried: the dialogs, the treasury and petty-cash bookkeeping of the game result
//! (`set_under_dog_cash_values`: not held, no rule of the game reads it; (F17.2 W2) a host-carry
//! record at the leave, `record_treasury`), the STAR, LONER and
//! STAFF inducements (only the purchase report counts them; so a double hire's
//! `remove_duplicate_player_inducements` changes nothing held), the hired players' ids, names
//! and shirt numbers, the added and removed player commands. (F17.1) The purchase report and the
//! double-hire reports are records on recording dice only (`report_purchase`): the counts the
//! purchase report reads of the sets go through the recorder's carry (`inducementsBought`).
//!
//! Payload: the phase (index of [`PHASE_NAMES`]), the available gold of the home and of the
//! away team in thousands (`PH_GOLD_HOME` / `PH_GOLD_AWAY` say a value is set), the parallel
//! flag (bit 0 of `PARALLEL`; above it the prayers bought by the home team in bits 1-4, by the
//! away team in bits 5-8, a Josef Bugman bought by the home team bit 9, by the away team bit
//! 10), the used gold of the home and of the away team in thousands.

use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::players::hire;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ind, ity, opt, pg, PlayerData, Position};
use crate::steps::{init_inducement, Field, FieldKind};

pub const PHASE: usize = 0;
pub const GOLD_HOME: usize = 1;
pub const GOLD_AWAY: usize = 2;
/// Bit 0 the parallel flag; the bits [`HIDDEN`] are outside the engine step's JSON.
pub const PARALLEL: usize = 3;
/// `usedInducementGoldHome` / `usedInducementGoldAway` in thousands (no JSON key).
pub const USED_HOME: usize = 4;
pub const USED_AWAY: usize = 5;

/// `PARALLEL`: `prayersBoughtHome` at bit 1 (4 bits), `prayersBoughtAway` at bit 5, and a
/// Josef Bugman bought by the home / the away team (the set's BUGMAN inducement, which no other
/// held word shows).
pub const PRAYERS_HOME_SHIFT: u8 = 1;
pub const PRAYERS_AWAY_SHIFT: u8 = 5;
pub const PRAYERS_MASK: i16 = 15;
pub const JOSEF_HOME: i16 = 1 << 9;
pub const JOSEF_AWAY: i16 = 1 << 10;
/// The bits of `PARALLEL` the engine's JSON does not carry.
pub const HIDDEN: i16 = !1;

/// `Entry::phase`: the home team's / the away team's available gold is set.
pub const PH_GOLD_HOME: u8 = 1 << 0;
pub const PH_GOLD_AWAY: u8 = 1 << 1;

/// The engine step's phase names, by payload value.
pub const PHASE_NAMES: &[&str] = &["INIT", "HOME", "AWAY", "DONE"];
pub const INIT: i16 = 0;
pub const HOME: i16 = 1;
pub const AWAY: i16 = 2;
pub const DONE: i16 = 3;

/// Java `StepBuyInducements.MAX_UNDERDOG_ALLOWANCE`.
pub const MAX_UNDERDOG_ALLOWANCE: i32 = 50_000;

pub const FIELDS: &[Field] = &[
    Field::new("stepPhase", PHASE, FieldKind::Names(PHASE_NAMES), INIT),
    Field::new("inducementGoldHome", GOLD_HOME, FieldKind::Thousands, 0).written(PH_GOLD_HOME),
    Field::new("inducementGoldAway", GOLD_AWAY, FieldKind::Thousands, 0).written(PH_GOLD_AWAY),
    Field::bit("inducementsSelectedParallel", PARALLEL, 0),
];
/// The buffered commands of the parallel mode (none in this translation, which never fills
/// the list).
pub const UNSET: &[&str] = &["inducementCommands"];

/// `Entry::phase` bits of an INIT entry: INDUCEMENTS is off or USE_PREDEFINED_INDUCEMENTS on.
pub const INIT_NO_INDUCEMENTS: u8 = 1 << 4;
/// INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV is on.
pub const INIT_EVEN_CTV: u8 = 1 << 5;
/// INDUCEMENTS_ALLOW_OVERDOG_SPENDING is on.
pub const INIT_OVERDOG_SPENDING: u8 = 1 << 6;
pub const INIT_MASK: u8 = INIT_NO_INDUCEMENTS | INIT_EVEN_CTV | INIT_OVERDOG_SPENDING;

/// The `INIT_*` bits of the three options as `is_option_enabled` reads them.
pub const fn init_bits(inducements: bool, predefined: bool, even_ctv: bool, overdog_spending: bool) -> u8 {
    let mut b = 0;
    if !inducements || predefined {
        b |= INIT_NO_INDUCEMENTS;
    }
    if even_ctv {
        b |= INIT_EVEN_CTV;
    }
    if overdog_spending {
        b |= INIT_OVERDOG_SPENDING;
    }
    b
}

/// `start` = `execute_step` in INIT (`init`), which runs before the first decision of a game.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[PHASE] != INIT || e.phase & (PH_GOLD_HOME | PH_GOLD_AWAY) != 0 {
        // (a) `start` runs once, on the step as it was built; `command` runs the later phases.
        debug_assert!(false, "a Buy Inducements step started twice");
        return Flow::Unported;
    }
    // Every check before the first change.
    let mut next = *e;
    let bits = next.phase & INIT_MASK;
    next.phase &= !INIT_MASK;
    let pos = &ctx.pos;
    if bits & INIT_NO_INDUCEMENTS != 0 {
        next.p[PHASE] = DONE;
        *e = next;
        return leave_step(&mut ctx.pos, &mut ctx.dice, e, fx);
    }
    let free_cash = pos.g.pregame.free_cash;
    let even = bits & INIT_EVEN_CTV != 0 || free_cash > 0;
    let petty = pos.g.pregame.petty_cash_from_tv_diff;
    let mut same_tv = false;
    let overdog_home = if petty[0] > 0 {
        next.p[PHASE] = AWAY;
        false
    } else if petty[1] > 0 {
        next.p[PHASE] = HOME;
        true
    } else if even {
        next.p[PHASE] = HOME;
        next.p[PARALLEL] |= 1;
        same_tv = true;
        true
    } else {
        next.p[PHASE] = DONE;
        next.p[GOLD_HOME] = 0;
        next.p[GOLD_AWAY] = 0;
        next.phase |= PH_GOLD_HOME | PH_GOLD_AWAY;
        *e = next;
        return leave_step(&mut ctx.pos, &mut ctx.dice, e, fx);
    };
    let allow_spending = bits & INIT_OVERDOG_SPENDING != 0 || same_tv;
    // `show_dialog(overdog, free_cash, true, allow_spending)`: `get_available_gold` with the
    // unlimited treasury.
    let t = !overdog_home as usize;
    let available = if allow_spending { free_cash + pos.g.pregame.treasury[t] } else { 0 };
    if !set_gold(&mut next, overdog_home, available) {
        return Flow::Unported;
    }
    if pos.g.pregame.min_inducement_cost[t] > available && !swap_team(pos, &mut next) {
        return Flow::Unported;
    }
    *e = next;
    if e.p[PHASE] == DONE {
        return leave_step(&mut ctx.pos, &mut ctx.dice, e, fx);
    }
    // The dialog of the team whose phase it is.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BUY_PRAYERS_AND_INDUCEMENTS, false);
    }
    Flow::Continue
}

/// The team's available gold in the payload. `false`: no whole thousand, or too large.
fn set_gold(e: &mut Entry, home: bool, available: i32) -> bool {
    if available % 1000 != 0 || available / 1000 > i16::MAX as i32 || available / 1000 < i16::MIN as i32 {
        return false;
    }
    if home {
        e.p[GOLD_HOME] = (available / 1000) as i16;
        e.phase |= PH_GOLD_HOME;
    } else {
        e.p[GOLD_AWAY] = (available / 1000) as i16;
        e.phase |= PH_GOLD_AWAY;
    }
    true
}

/// `handle_command`: CLIENT_BUY_INDUCEMENTS (`apply_purchase` for the command's team; nothing
/// bought changes nothing: the set gains no inducement, the used gold stays 0, no prayers),
/// then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::BUY_NOTHING && a.kind != act::BUY_INDUCEMENTS {
        return Flow::Unported;
    }
    // `execute_step`: HOME / AWAY → `swap_team`.
    if e.p[PHASE] != HOME && e.p[PHASE] != AWAY {
        return Flow::Unported;
    }
    // Every check before the first change.
    let mut next = *e;
    let mut pos = ctx.pos;
    let mut doubles = [0u8; 2];
    if a.kind == act::BUY_INDUCEMENTS {
        match apply_purchase_counting(&mut pos, &mut next, a) {
            Some(d) => doubles = d,
            None => return Flow::Unported,
        }
    }
    if !swap_team(&pos, &mut next) {
        return Flow::Unported;
    }
    if next.p[PHASE] == DONE && !leave_holds(&pos, &next) {
        return Flow::Unported;
    }
    if D::RECORDS && a.kind == act::BUY_INDUCEMENTS {
        // (F17.1) The recorder's carry: the Bugman's XXXXXX in the team's KO recovery bonus.
        let n = purchase_counts(a).map_or(0, |c| c[ity::BUGMANS_XXXXXX].max(0));
        if n > 0 {
            ctx.dice.report(crate::report::Rep::KoBonusBugmans { team: (e.p[PHASE] != HOME) as u8, n: n as i8 });
        }
        record_purchase(&mut ctx.dice, a, doubles);
    }
    if D::RECORDS {
        report_purchase(&mut ctx.dice, &pos, e, &next, a, doubles);
    }
    *e = next;
    ctx.pos = pos;
    if e.p[PHASE] == DONE {
        return leave_step(&mut ctx.pos, &mut ctx.dice, e, fx);
    }
    // The other team's dialog.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BUY_PRAYERS_AND_INDUCEMENTS, false);
    }
    Flow::Continue
}

/// (F17.2 W2) The host carry's inducement-set records of a purchase `a` (applied): each bought
/// type but the prayers joins the team's set with its count and no use (`turnData.getInducementSet()
/// .add(set)`, each type replaced), then each double hire of a star (`doubles[0]`) or staff
/// member (`doubles[1]`) takes one off the STAR / STAFF inducement of both teams
/// (`remove_duplicate_player_inducements`).
fn record_purchase<D: Dice>(dice: &mut D, a: &Action, doubles: [u8; 2]) {
    use crate::report::{ind_op, inducement};
    let home = a.b != 0;
    if let Some(counts) = purchase_counts(a) {
        for (k, &n) in counts.iter().enumerate() {
            if n >= 0 && k != ity::PRAYERS {
                inducement(dice, home, k, ind_op::SET, n, 0);
            }
        }
    }
    for (kind, n) in [(ity::STAR_PLAYERS, doubles[0]), (ity::INFAMOUS_STAFF, doubles[1])] {
        if n > 0 {
            inducement(dice, true, kind, ind_op::REDUCE, n as i16, 0);
            inducement(dice, false, kind, ind_op::REDUCE, n as i16, 0);
        }
    }
}

/// (F17.1) The records of a team's answer (`before` the step at the command, `after` it with the
/// purchase applied): the purchase's counts as `generate_report` reads the team's set
/// (`Rep::InducementsBoughtSet`, into the recorder's carry), the double hires
/// (`ReportDoubleHiredStarPlayer` / `ReportDoubleHiredStaff`, each taking one off both teams'
/// STAR or STAFF inducement in the carry), then, not parallel, the team's
/// `ReportPrayersAndInducementsBought` (parallel: at the leave, `leave_step`).
fn report_purchase<D: Dice>(dice: &mut D, pos: &Position, before: &Entry, after: &Entry, a: &Action, doubles: [u8; 2]) {
    use crate::report::Rep;
    let (team, counts) = if a.kind == act::BUY_INDUCEMENTS {
        (if a.b != 0 { 0u8 } else { 1 }, purchase_counts(a).unwrap_or([-1; ity::N]))
    } else {
        (if before.p[PHASE] == HOME { 0 } else { 1 }, [-1; ity::N])
    };
    let mut other = 0i16;
    for (k, &n) in counts.iter().enumerate() {
        if n > 0 && !matches!(k, ity::STAR_PLAYERS | ity::MERCENARIES | ity::INFAMOUS_STAFF) {
            other += n;
        }
    }
    dice.report(Rep::InducementsBoughtSet {
        team,
        other,
        staff: counts[ity::INFAMOUS_STAFF],
        stars: counts[ity::STAR_PLAYERS],
        mercs: counts[ity::MERCENARIES].max(0),
    });
    for _ in 0..doubles[0] {
        dice.report(Rep::DoubleHiredStarPlayer);
    }
    for _ in 0..doubles[1] {
        dice.report(Rep::DoubleHiredStaff);
    }
    if after.p[PARALLEL] & 1 == 0 {
        report_bought(dice, pos, after, team);
    }
}

/// `ReportPrayersAndInducementsBought(team, inducements, stars, mercenaries, usedGold, teamValue
/// + usedGold)` (the counts the recorder's carry holds: `Rep::InducementsBoughtSet`).
fn report_bought<D: Dice>(dice: &mut D, pos: &Position, e: &Entry, team: u8) {
    let used = e.p[if team == 0 { USED_HOME } else { USED_AWAY }] as i32 * 1000;
    let new_tv = pos.g.pregame.team_value[team as usize & 1] + used;
    dice.report(crate::report::Rep::PrayersAndInducementsBought { team, inducements: 0, stars: 0, mercs: 0, gold: used, new_tv });
}

/// The counts of a purchase by type (`ity`), -1 for a type it does not name; the last of a
/// repeated type wins (`InducementSet::add_inducement` keys by type). `None`: a square that
/// names no type or a count below 0.
pub fn purchase_counts(a: &Action) -> Option<[i16; ity::N]> {
    let mut counts = [-1i16; ity::N];
    let sq = a.path.as_slice();
    for c in &sq[..sq.len() - hire_squares(a)?] {
        if c.x < 0 || c.x as usize >= ity::N || c.y < 0 {
            return None;
        }
        counts[c.x as usize] = c.y as i16;
    }
    Some(counts)
}

/// `act::BUY_INDUCEMENTS`' hires: after the purchases, per hire two path squares, the first
/// `(HIRE_X + code, skill)` (code [`hcode`]; the skill a mercenary's extra skill as
/// `SkillId as u8 as i8`, else 0), the second the candidate's key (`players::hire_key` of the
/// position id) as `(low byte, high byte)`, each as `u8 as i8`.
pub const HIRE_X: i8 = 100;

/// The codes of a hire.
pub mod hcode {
    pub const STAR: i8 = 1;
    pub const STAFF: i8 = 2;
    pub const MERCENARY: i8 = 3;
    /// A mercenary with an extra skill.
    pub const MERCENARY_SKILL: i8 = 4;
}

/// The squares of a purchase's hires (an even count from the first square at or above
/// [`HIRE_X`]). `None`: a hire square out of its form.
fn hire_squares(a: &Action) -> Option<usize> {
    let sq = a.path.as_slice();
    let first = sq.iter().position(|c| c.x >= HIRE_X).unwrap_or(sq.len());
    let n = sq.len() - first;
    let mut k = first;
    while k < sq.len() {
        let code = sq[k].x - HIRE_X;
        if n % 2 != 0 || !(hcode::STAR..=hcode::MERCENARY_SKILL).contains(&code) {
            return None;
        }
        k += 2;
    }
    Some(n)
}

/// One hire of a command: the candidate kind (`players::hire`), the key and a mercenary's extra
/// skill.
#[derive(Clone, Copy)]
struct Hire {
    kind: u8,
    key: u16,
    skill: Option<SkillId>,
}

/// The hires of `a` in its order. `None`: out of form, more than fit.
fn hires_of(a: &Action) -> Option<(usize, [Hire; HIRES_CAP])> {
    let n = hire_squares(a)?;
    let sq = a.path.as_slice();
    let mut out = [Hire { kind: 0, key: 0, skill: None }; HIRES_CAP];
    let mut k = sq.len() - n;
    let mut i = 0;
    while k < sq.len() {
        let code = sq[k].x - HIRE_X;
        let skill = if code == hcode::MERCENARY_SKILL {
            let s = sq[k].y as u8;
            if s as usize >= SkillId::COUNT {
                return None;
            }
            Some(SkillId::from_u8(s))
        } else {
            None
        };
        let kind = match code {
            hcode::STAR => hire::STAR,
            hcode::STAFF => hire::STAFF,
            _ => hire::MERCENARY,
        };
        out[i] = Hire { kind, key: sq[k + 1].x as u8 as u16 | (sq[k + 1].y as u8 as u16) << 8, skill };
        i += 1;
        k += 2;
    }
    Some((i, out))
}

/// The most hires a path holds.
const HIRES_CAP: usize = crate::geom::Path::CAP / 2;

/// A mercenary's extra skill (m37 r18 step 7: in `players.rs`, which makes a hired player from
/// his origin).
pub use crate::players::merc_skill;

/// `add_star_players`, `add_staff`, `add_mercenaries` (in that order, each kind's double hires
/// removed at its end) for team `t` on copies: the gold in thousands, and the double hires of
/// stars and of staff (the players removed from the other team). `None`: a hire the fast core
/// does not play.
fn hire_players(pos: &mut Position, t: usize, n: usize, hires: &[Hire; HIRES_CAP]) -> Option<(i32, [u8; 2])> {
    use crate::board::{Slot, TEAM_SLOTS};
    use crate::players::origin;
    // (m37 r18 step 7) The table stays: a hired player is the position's (`Players::hire`), a
    // double hire leaves the other team's list (`Players::remove_shift`).
    let raise = *pos.players.raise();
    let o = 1 - t;
    let mut gold = 0i32;
    let mut doubles = [0u8; 2];
    for kind in [hire::STAR, hire::STAFF, hire::MERCENARY] {
        // The other team's players of the kind by name, as the maps of the engine take them
        // before the kind's hires (the last of a name wins).
        let mut removed: [Slot; HIRES_CAP] = [0; HIRES_CAP];
        let mut n_removed = 0;
        for h in &hires[..n] {
            if h.kind != kind {
                continue;
            }
            let c = raise.hires.find(t, kind, h.key)?;
            gold += raise.hires.cost[t][c] as i32;
            let name = raise.hires.name[t][c];
            if kind != hire::MERCENARY && !raise.hires.both[(kind - 1) as usize] {
                let base = o * TEAM_SLOTS;
                let mut s = base + pos.g.team_players[o] as usize;
                let mut hit = None;
                while s > base {
                    s -= 1;
                    if pos.players.hire_kind(s as Slot) == kind && pos.players.hire_name(s as Slot) == name {
                        hit = Some(s as Slot);
                        break;
                    }
                }
                if let Some(s) = hit {
                    if removed[..n_removed].contains(&s) {
                        return None;
                    }
                    removed[n_removed] = s;
                    n_removed += 1;
                    continue;
                }
            }
            if !raise.hires.hireable[t][c] {
                return None;
            }
            let mut d = raise.hires.data[t][c];
            let mut extra = None;
            if let Some(k) = h.skill {
                if kind != hire::MERCENARY {
                    return None;
                }
                gold += raise.hires.merc_skill_cost as i32;
                d = merc_skill(&d, k)?;
                // The extra skill is his origin's where it changes him (his count then the one
                // the conversion worked out, `Players::trainable`).
                if d != raise.hires.data[t][c] {
                    extra = Some(k);
                }
            }
            // (His kind and name: a star's and a staff member's, a mercenary none, by origin.)
            let slot = add_player(pos, t, origin::hire(t, c, extra), &d)? as usize;
            // `StepMvp::find_eligible_player_ids`: a star, a mercenary, a staff member is none.
            pos.g.mvp_ineligible[t] |= 1 << (slot % TEAM_SLOTS);
        }
        // The double hires leave the other team, from the highest slot down (the slots of the
        // players after one move down as the list closes up).
        if kind != hire::MERCENARY {
            doubles[(kind == hire::STAFF) as usize] = n_removed as u8;
        }
        removed[..n_removed].sort_unstable();
        for &s in removed[..n_removed].iter().rev() {
            remove_player(pos, o, s)?;
        }
    }
    set_raise_slots(pos)?;
    Some((gold, doubles))
}

/// (12-30) The hires of the purchase `a` for team `t` (0 home, 1 away) on `pos`: [`hire_players`]
/// (its raise slots set by `set_raise_slots`), the hires' gold in thousands. `None`: a hire out of
/// form or one the fast core does not play (the refusal). A purchase with no hire: `Some(0)`,
/// nothing changed. The command (`apply_purchase`) and the game start (`game_start`, checking
/// a purchase input on the pre-game position) take this one path.
pub fn buy(pos: &mut Position, t: usize, a: &Action) -> Option<i32> {
    buy_counting(pos, t, a).map(|(g, _)| g)
}

/// [`buy`], with the double hires of stars and of staff.
fn buy_counting(pos: &mut Position, t: usize, a: &Action) -> Option<(i32, [u8; 2])> {
    let (n, hires) = hires_of(a)?;
    if n == 0 {
        return Some((0, [0; 2]));
    }
    hire_players(pos, t, n, &hires)
}

/// A player joins team `t` (`team.players.push`, `set_player_state(RESERVE)`,
/// `put_player_into_box`): the team's next slot holds `d`, made from origin `o` (m37 r18 step 7:
/// [`Players::hire`](crate::players::Players::hire), his Intensive Training count, categories,
/// hire kind and name by his origin), a RESERVE in his box. `None`: a full team, a player that
/// raises infected players in a match where none did (the raise candidates the engine's
/// conversion holds would be another set), or a player the position cannot hold.
pub(crate) fn add_player(pos: &mut Position, t: usize, o: u16, d: &PlayerData) -> Option<crate::board::Slot> {
    use crate::board::{Slot, TEAM_SLOTS};
    // (A match that has such a player already holds its raise candidates, `raise_of`.)
    let raises = |p: &PlayerData| p.has_prop(crate::props::prop::ALLOWS_RAISING_LINEMAN);
    if raises(d) && !pos.players.iter().any(raises) {
        return None;
    }
    let k = pos.g.team_players[t] as usize;
    if k >= TEAM_SLOTS {
        return None;
    }
    let slot = (t * TEAM_SLOTS + k) as Slot;
    if !pos.players.hire(slot, o) || pos.players[slot as usize] != *d {
        return None;
    }
    // (m37 lane T r16, class a) A held candidate's categories are made by the start or the
    // conversion from the roster data (`categories_of`: always known).
    debug_assert!(pos.players.categories(slot) != crate::players::CATEGORIES_UNKNOWN, "a hire or rookie whose categories are not known");
    pos.board.set_state(slot, RESERVE_STATE);
    crate::injury::put_into_box(pos, slot);
    pos.g.team_players[t] += 1;
    Some(slot)
}

/// Each team that can still raise has its raise slot at its first slot after its players
/// (`raise_of`; m37 r18 step 7: the position's, [`Players::set_raise_slot`](crate::players::Players::set_raise_slot)).
/// `None`: (m37 r15) a team that can raise filled to 32 players (the caller is unported).
pub(crate) fn set_raise_slots(pos: &mut Position) -> Option<()> {
    use crate::board::{Slot, TEAM_SLOTS};
    for u in 0..2 {
        let k = pos.g.team_players[u] as usize;
        if !pos.players.raise().held[u] || pos.players.cell()[u] != 0 {
            continue;
        }
        if k >= TEAM_SLOTS {
            // (m37 r15, a stated limit: a raising team is held up to 31 players, the board holds
            // 32 a team) A hire or rookies that fill a team that can still raise: its raise would
            // be the 33rd player. Refused (class c, as `entry::raise_unheld` at entry).
            return None;
        }
        if !pos.players.set_raise_slot(u, (u * TEAM_SLOTS + k) as Slot) {
            return None;
        }
    }
    Some(())
}

const RESERVE_STATE: crate::pstate::PState = crate::pstate::PState(crate::pstate::RESERVE);

/// The player of slot `s` of team `o` leaves (`players.retain`, `remove_player`): the team's
/// later players move down a slot (m37 r18 step 7: [`Players::remove_shift`](crate::players::Players::remove_shift),
/// each with his temporaries and metadata). `None`: something of a later slot the fast core does
/// not move (an overlay entry, a used skill, a chomp, the acting player), or the match's last
/// player that raises infected players.
fn remove_player(pos: &mut Position, o: usize, s: crate::board::Slot) -> Option<()> {
    use crate::board::{Slot, NO_SLOT, TEAM_SLOTS};
    let end = o * TEAM_SLOTS + pos.g.team_players[o] as usize;
    let s = s as usize;
    if s >= end || pos.g.overlay.any() || (pos.acting.slot != NO_SLOT && (pos.acting.slot as usize) >= s && (pos.acting.slot as usize) < end) {
        return None;
    }
    if pos.used[s..end].iter().any(|u| *u != crate::state::UsedSet::EMPTY) {
        return None;
    }
    // The match's last player that raises infected players (its raise candidates would go).
    let raises = |p: &PlayerData| p.has_prop(crate::props::prop::ALLOWS_RAISING_LINEMAN);
    if raises(&pos.players[s]) && pos.players.iter().filter(|p| raises(p)).count() == 1 {
        return None;
    }
    // A full team that could raise gets its raise candidates back (`raise_of` holds none for it).
    let could_raise = (pos.g.masters_of_undeath[o] || pos.players.iter().any(raises)) && !pos.g.raised[o];
    if end == (o + 1) * TEAM_SLOTS && could_raise {
        return None;
    }
    if !pos.board.remove_and_close(s as Slot, end as Slot) {
        return None;
    }
    if !pos.players.remove_shift(s as Slot, end) {
        return None;
    }
    pos.g.team_players[o] -= 1;
    // The team's slot masks close up as its list does.
    let k = s % TEAM_SLOTS;
    let close = |m: u32| m & ((1u32 << k) - 1) | m.checked_shr(k as u32 + 1).unwrap_or(0) << k;
    pos.g.mvp_ineligible[o] = close(pos.g.mvp_ineligible[o]);
    pos.g.leaders[o] = close(pos.g.leaders[o]);
    pos.g.zapped[o] = close(pos.g.zapped[o]);
    pos.turn[o].acted = close(pos.turn[o].acted);
    Some(())
}

/// `apply_purchase` for the team of `a.b`, on copies; `false`: a purchase the fast core does
/// not play (nothing is to be kept).
fn apply_purchase(pos: &mut Position, e: &mut Entry, a: &Action) -> bool {
    apply_purchase_counting(pos, e, a).is_some()
}

/// [`apply_purchase`], with the double hires of stars and of staff (`None`: not played).
fn apply_purchase_counting(pos: &mut Position, e: &mut Entry, a: &Action) -> Option<[u8; 2]> {
    let home = a.b != 0;
    let t = !home as usize;
    let counts = purchase_counts(a)?;
    let mut doubles = [0u8; 2];
    let ok = (|| {
    // `inducementCosts(team, set)`: value × the cost of the type (prayers included).
    let mut cost: i32 = 0;
    for (k, &n) in counts.iter().enumerate() {
        if n < 0 {
            continue;
        }
        // A count of 0 adds the type without a use (not held).
        if n == 0 {
            return false;
        }
        let c = pos.g.pregame.costs[t][k];
        if c == ity::UNHELD {
            return false;
        }
        cost += n as i32 * c as i32;
    }
    // The prayers leave the set: their value is the prayers bought.
    let prayers = counts[ity::PRAYERS].max(0);
    if prayers > PRAYERS_MASK {
        return false;
    }
    if !add_to_set(pos, home, &counts) {
        return false;
    }
    // `starCost + staffCost + mercCost`.
    match buy_counting(pos, t, a) {
        Some((g, d)) => {
            cost += g;
            doubles = d;
        }
        None => return false,
    }
    if cost > i16::MAX as i32 {
        return false;
    }
    // (12-29) `handleTeamInducements`: `usedInducementGold > availableInducementGold` throws
    // "spent more gold than should be available" (StepBuyInducements.java:179-183); a team
    // whose gold is not set unboxes a null Integer there (the same refusal).
    let (gold, set) = if home { (GOLD_HOME, PH_GOLD_HOME) } else { (GOLD_AWAY, PH_GOLD_AWAY) };
    if e.phase & set == 0 || cost > e.p[gold] as i32 {
        return false;
    }
    let (shift, josef) = if home { (PRAYERS_HOME_SHIFT, JOSEF_HOME) } else { (PRAYERS_AWAY_SHIFT, JOSEF_AWAY) };
    e.p[PARALLEL] = e.p[PARALLEL] & !(PRAYERS_MASK << shift | josef)
        | prayers << shift
        | if counts[ity::JOSEF_BUGMAN] > 0 { josef } else { 0 };
    e.p[if home { USED_HOME } else { USED_AWAY }] = cost as i16;
    true
    })();
    ok.then_some(doubles)
}

/// `turnData.getInducementSet().add(set)` on an empty set, as the fast core holds the set: the
/// words the rules read of it (each as `convert::turn_data` and `position_of` read them from the
/// engine's set). `false`: a set those words cannot hold. The prayers, STAR, LONER, STAFF and
/// BUGMAN inducements leave no word (the BUGMAN one is kept by the step).
pub fn add_to_set(pos: &mut Position, home: bool, counts: &[i16; ity::N]) -> bool {
    let t = !home as usize;
    let n = |k: usize| counts[k].max(0);
    let has = |k: usize| counts[k] > 0;
    // Refused sets: more than one mascot or Weather Mage (the uses the held bits cannot count),
    // a Josef Bugman with the types its replacement adds. (A bought Bribery and Corruption is
    // its REROLL_ARGUE uses, `bribery_left`; the leave's grant replaces it with one use.)
    // (m37 round 10, an option gate) More wizards than the zap entries hold with the zaps the
    // game can hold already (`inducementWizardsMax` has no maximum; `players::ZAP_HELD`, 8).
    if n(ity::TEAM_MASCOT) > 1 || n(ity::WEATHER_MAGE) > 1 || crate::entry::zaps_possible(pos) + n(ity::WIZARD) as usize > crate::players::ZAP_HELD {
        return false;
    }
    if has(ity::JOSEF_BUGMAN) && (counts[ity::BUGMANS_XXXXXX] >= 0 || counts[ity::DWARFEN_WISDOM] >= 0) {
        return false;
    }
    let fits = |v: i16| v <= i8::MAX as i16;
    let td = pos.turn[t];
    let sums = [
        td.chefs as i16 + n(ity::HALFLING_MASTER_CHEF),
        td.bribes as i16 + n(ity::BRIBES),
        td.argue_bonus as i16 + n(ity::BIASED_REF),
        td.biased_refs as i16 + n(ity::BIASED_REF),
        td.add_cheerleaders as i16 + n(ity::TEMP_CHEERLEADER),
        td.add_coaches as i16 + n(ity::PART_TIME_COACH),
        td.ko_recovery_bonus as i16 + n(ity::BLOODWEISER_BABES) + n(ity::BUGMANS_XXXXXX),
        n(ity::WIZARD),
        n(ity::THROW_A_ROCK),
        n(ity::EXTRA_TEAM_TRAINING),
        n(ity::WANDERING_APOTHECARIES),
        n(ity::PLAGUE_DOCTOR),
        n(ity::MORTUARY_ASSISTANT),
        td.bribery_left as i16 + n(ity::BRIBERY_AND_CORRUPTION),
        n(ity::BRETONNIAN_PASTRIES),
    ];
    if !sums.iter().all(|&v| fits(v)) {
        return false;
    }
    let td = &mut pos.turn[t];
    td.chefs = sums[0] as i8;
    td.bribes = sums[1] as i8;
    td.argue_bonus = sums[2] as i8;
    td.biased_refs = sums[3] as i8;
    td.add_cheerleaders = sums[4] as i8;
    td.add_coaches = sums[5] as i8;
    td.ko_recovery_bonus = sums[6] as i8;
    td.bribery_left = sums[13] as i8;
    // `wizards`: the uses left of "wizard" (-1 without it); `rocks` those of "throwARock".
    if has(ity::WIZARD) {
        td.wizards = sums[7] as i8;
    }
    if has(ity::THROW_A_ROCK) {
        td.rocks = sums[8] as i8;
    }
    // The `ind::*` bits: a use left (every bought type has its count as uses left).
    let mut bits = 0;
    if has(ity::WIZARD) || has(ity::THROW_A_ROCK) {
        bits |= ind::SPELL_OR_ROCK;
    }
    if has(ity::WEATHER_MAGE) {
        bits |= ind::WEATHER;
    }
    if has(ity::BRETONNIAN_PASTRIES) {
        bits |= ind::KNOCKOUT_RESERVE;
        // Its uses left (`TurnData::pastries_left`, 12-26).
        td.pastries_left = sums[14] as i8;
    }
    if has(ity::TEAM_MASCOT) {
        bits |= ind::MASCOT | ind::CONDITIONAL_REROLL | ind::REROLL_CHEERING_FANS;
    }
    if has(ity::DWARFEN_WISDOM) {
        bits |= ind::RESETUP;
    }
    if has(ity::MORTUARY_ASSISTANT) || has(ity::PLAGUE_DOCTOR) {
        bits |= ind::REGENERATION;
    }
    // Their uses left (`TurnData::mortuary_left`, `plague_regen_left`).
    if has(ity::MORTUARY_ASSISTANT) {
        td.mortuary_left = sums[12] as i8;
    }
    if has(ity::PLAGUE_DOCTOR) {
        td.plague_regen_left = sums[11] as i8;
    }
    td.inducements |= bits;
    // `StateMechanic::add_re_rolls` / `add_apothecaries`: the first inducement with the usage.
    if has(ity::EXTRA_TEAM_TRAINING) {
        pos.g.extra_rerolls[t] = sums[9] as i8;
    }
    if has(ity::WANDERING_APOTHECARIES) {
        pos.g.extra_apothecaries[t] = sums[10] as i8;
    }
    if has(ity::PLAGUE_DOCTOR) {
        pos.g.extra_plague_doctors[t] = sums[11] as i8;
    }
    if has(ity::RIOTOUS_ROOKIES) {
        // (The value: a batch of rookies each, 12-26.)
        pos.g.pregame.flags |= pg::add_linemen_bits(home, n(ity::RIOTOUS_ROOKIES) as i32);
    }
    true
}

/// `leave_step`'s grants on the held words: whether they fit (`false`: the step is unported).
fn leave_holds(pos: &Position, e: &Entry) -> bool {
    [(0usize, JOSEF_HOME), (1, JOSEF_AWAY)]
        .iter()
        .all(|&(t, bit)| e.p[PARALLEL] & bit == 0 || pos.turn[t].ko_recovery_bonus < i8::MAX)
}

/// `swap_team`: to the team whose gold is not set yet, which gets its dialog when it can
/// afford the cheapest inducement; DONE otherwise. `false`: the gold is not held (no change).
fn swap_team(pos: &Position, e: &mut Entry) -> bool {
    let to_home = if e.p[PHASE] == HOME && e.phase & PH_GOLD_AWAY == 0 {
        false
    } else if e.p[PHASE] == AWAY && e.phase & PH_GOLD_HOME == 0 {
        true
    } else {
        e.p[PHASE] = DONE;
        return true;
    };
    let pg = &pos.g.pregame;
    let unlimited = e.p[PARALLEL] & 1 != 0 || pg.flags & pg::ALWAYS_USE_TREASURY != 0;
    // `get_available_gold` with the other team's used gold.
    let other_used = e.p[if to_home { USED_AWAY } else { USED_HOME }] as i32 * 1000;
    let available = available_gold(pos, to_home, unlimited, other_used);
    if available % 1000 != 0 || available / 1000 > i16::MAX as i32 || available / 1000 < i16::MIN as i32 {
        return false;
    }
    let t = !to_home as usize;
    if to_home {
        e.p[PHASE] = HOME;
        e.p[GOLD_HOME] = (available / 1000) as i16;
        e.phase |= PH_GOLD_HOME;
    } else {
        e.p[PHASE] = AWAY;
        e.p[GOLD_AWAY] = (available / 1000) as i16;
        e.phase |= PH_GOLD_AWAY;
    }
    // `show_dialog`: a dialog when the team can afford the cheapest inducement.
    if pg.min_inducement_cost[t] > available {
        e.p[PHASE] = DONE;
    }
    true
}

/// `get_available_gold(free_cash, use_unlimited_treasury, allow_spending = true)` of the team,
/// with `other_used` the gold the other team spent.
pub fn available_gold(pos: &Position, home: bool, unlimited: bool, other_used: i32) -> i32 {
    let pg = &pos.g.pregame;
    let t = !home as usize;
    let free_cash = pg.free_cash;
    if unlimited {
        free_cash + pg.treasury[t]
    } else {
        let petty_cash = (other_used - free_cash).max(0) + pg.petty_cash_from_tv_diff[t] + free_cash;
        let allowance = if pg.flags & pg::ALLOW_UNDERDOG_SPENDING != 0 { MAX_UNDERDOG_ALLOWANCE } else { 0 };
        petty_cash + allowance.min(pg.treasury[t])
    }
}

/// (F17.2 W2) The leave's treasury and petty-cash bookkeeping (`Res::Treasury`, host carry): a
/// team without petty cash, or INDUCEMENTS_ALWAYS_USE_TREASURY, spent its used gold above the
/// free cash from its treasury; the underdog `setUnderDogCashValues` with the treasury share of
/// the last dialog shown, which is its own (the overdog is asked first; none shown: 0).
fn record_treasury<D: Dice>(dice: &mut D, pos: &Position, e: &Entry) {
    for r in treasury_records(pos, e) {
        dice.report(crate::report::Rep::Res(r));
    }
}

/// The two teams' `Res::Treasury` of [`record_treasury`], home first.
fn treasury_records(pos: &Position, e: &Entry) -> [crate::report::Res; 2] {
    let pg = &pos.g.pregame;
    let free_cash = pg.free_cash;
    let always = pg.flags & pg::ALWAYS_USE_TREASURY != 0;
    [(0usize, USED_HOME, GOLD_HOME, PH_GOLD_HOME), (1, USED_AWAY, GOLD_AWAY, PH_GOLD_AWAY)].map(|(t, used_at, gold_at, set)| {
        let used = e.p[used_at] as i32 * 1000;
        if pg.petty_cash_from_tv_diff[t] == 0 || always {
            crate::report::Res::Treasury { home: t == 0, spent: (used - free_cash).max(0), petty_used: 0, underdog: false }
        } else {
            let shown = e.phase & set != 0;
            let available = if shown { e.p[gold_at] as i32 * 1000 } else { 0 };
            let allowance = if pg.flags & pg::ALLOW_UNDERDOG_SPENDING != 0 { MAX_UNDERDOG_ALLOWANCE } else { 0 };
            let share = if shown { allowance.min(pg.treasury[t]) } else { 0 };
            let unspent = available - used;
            let spent = share - unspent.min(share);
            let petty_used = (used - spent - free_cash).min(available - free_cash);
            crate::report::Res::Treasury { home: t == 0, spent, petty_used, underdog: true }
        }
    })
}

/// `leave_step`.
fn leave_step<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx) -> Flow {
    let new_tv_home = pos.g.pregame.team_value[0] + e.p[USED_HOME] as i32 * 1000;
    let new_tv_away = pos.g.pregame.team_value[1] + e.p[USED_AWAY] as i32 * 1000;
    if D::RECORDS && e.p[PARALLEL] & 1 != 0 {
        // Parallel: `ReportPrayersAndInducementsBought` of the home team, then of the away team.
        report_bought(dice, pos, e, 0);
        report_bought(dice, pos, e, 1);
    }
    if D::RECORDS {
        record_treasury(dice, pos, e);
    }
    // The opening kick-off (`opening_kickoff_sequence_for`, `apply_ask_for_kick_after_roll`,
    // `apply_dwarfen_wisdom`).
    crate::seqs::kickoff(fx, true, pos.g.options & opt::ASK_FOR_KICK_AFTER_ROLL != 0);
    let first_home = new_tv_home > new_tv_away;
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, first_home, false);
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, !first_home, false);
    fx.push(&[Entry::new(StepId::RiotousRookies)]);
    fx.push(&[Entry::new(StepId::Prayers)]);
    // `grant_special_rule_inducements`: Bribery and Corruption, one use ("briberyAndCorruption",
    // value 1, REROLL_ARGUE; `add_inducement` replaces a bought one). Then, from DWARFEN_WISDOM on,
    // `replace_bugman_inducement`: a bought Josef Bugman leaves the set, Bugman's XXXXXX
    // (ADD_TO_KO_RECOVERY, value 1) and Dwarfen Wisdom (RESETUP_D3_PLAYERS, value 1) join it
    // (neither was bought with him: `add_to_set`).
    for (t, bit, josef) in [(0, pg::BRIBERY_AND_CORRUPTION_HOME, JOSEF_HOME), (1, pg::BRIBERY_AND_CORRUPTION_AWAY, JOSEF_AWAY)] {
        if pos.g.pregame.flags & bit != 0 {
            pos.turn[t].bribery_left = 1;
            // `ReportBriberyAndCorruptionReRoll(team, "ADDED")` (the home team's before the
            // away team's; the Bugman's change between them makes no report).
            if D::RECORDS {
                dice.report(crate::report::Rep::BriberyReRoll { team: t as u8, used: false });
                crate::report::inducement(dice, t == 0, ity::BRIBERY_AND_CORRUPTION, crate::report::ind_op::SET, 1, 0);
            }
        }
        if e.p[PARALLEL] & josef != 0 {
            pos.turn[t].ko_recovery_bonus += 1;
            if D::RECORDS {
                dice.report(crate::report::Rep::KoBonusBugmans { team: t as u8, n: 1 });
                use crate::report::{ind_op, inducement};
                inducement(dice, t == 0, ity::JOSEF_BUGMAN, ind_op::REMOVE, 0, 0);
                inducement(dice, t == 0, ity::BUGMANS_XXXXXX, ind_op::SET, 1, 0);
                inducement(dice, t == 0, ity::DWARFEN_WISDOM, ind_op::SET, 1, 0);
            }
            pos.turn[t].inducements |= ind::RESETUP;
        }
    }
    e.p[PHASE] = DONE;
    fx.publish(ParamKey::TvHome, new_tv_home);
    fx.publish(ParamKey::TvAway, new_tv_away);
    fx.publish(ParamKey::PrayersBoughtHome, (e.p[PARALLEL] >> PRAYERS_HOME_SHIFT & PRAYERS_MASK) as i32);
    fx.publish(ParamKey::PrayersBoughtAway, (e.p[PARALLEL] >> PRAYERS_AWAY_SHIFT & PRAYERS_MASK) as i32);
    Flow::Next
}

/// `set_parameter`: the step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn waiting(phase: i16, gold_home: Option<i16>, gold_away: Option<i16>) -> Entry {
        let mut e = Entry::new(StepId::BuyInducements).with(PHASE, phase);
        if let Some(g) = gold_home {
            e.p[GOLD_HOME] = g;
            e.phase |= PH_GOLD_HOME;
        }
        if let Some(g) = gold_away {
            e.p[GOLD_AWAY] = g;
            e.phase |= PH_GOLD_AWAY;
        }
        e
    }

    fn nothing() -> Action {
        Action::new(act::BUY_NOTHING, 0, 0)
    }

    /// (F17.2 W2) The leave's bookkeeping (`leave_step` + `set_under_dog_cash_values`): the
    /// overdog spent its used gold above the free cash from its treasury; the underdog's unspent
    /// gold comes off its treasury share first, the rest of its spend is petty cash.
    #[test]
    fn the_treasury_records_are_the_engines_bookkeeping() {
        use crate::report::Res;
        let mut pos = Position::blank();
        pos.g.pregame.treasury = [80_000, 400_000];
        pos.g.pregame.petty_cash_from_tv_diff = [100_000, 0];
        let mut e = Entry::new(StepId::BuyInducements);
        e.p[GOLD_HOME] = 150;
        e.p[GOLD_AWAY] = 400;
        e.phase |= PH_GOLD_HOME | PH_GOLD_AWAY;
        e.p[USED_HOME] = 120;
        e.p[USED_AWAY] = 30;
        assert_eq!(
            treasury_records(&pos, &e),
            [Res::Treasury { home: true, spent: 20_000, petty_used: 100_000, underdog: true }, Res::Treasury { home: false, spent: 30_000, petty_used: 0, underdog: false }]
        );
        // All of it unspent: no treasury; INDUCEMENTS_ALWAYS_USE_TREASURY: the used gold.
        e.p[USED_HOME] = 0;
        assert_eq!(treasury_records(&pos, &e)[0], Res::Treasury { home: true, spent: 0, petty_used: 0, underdog: true });
        e.p[USED_HOME] = 120;
        pos.g.pregame.flags |= pg::ALWAYS_USE_TREASURY;
        assert_eq!(treasury_records(&pos, &e)[0], Res::Treasury { home: true, spent: 120_000, petty_used: 0, underdog: false });
    }

    /// `get_available_gold`: unlimited → free cash + treasury, no petty cash; otherwise the
    /// petty cash from the team value difference (+ the other team's spend above the free
    /// cash) + the free cash + the treasury up to the underdog allowance (none when
    /// INDUCEMENTS_ALLOW_UNDERDOG_SPENDING is off).
    #[test]
    fn the_available_gold_is_the_engines() {
        let mut pos = Position::blank();
        pos.g.pregame.treasury = [80_000, 30_000];
        pos.g.pregame.petty_cash_from_tv_diff = [0, 150_000];
        assert_eq!(available_gold(&pos, true, true, 0), 80_000);
        assert_eq!(available_gold(&pos, false, false, 0), 150_000 + 30_000);
        assert_eq!(available_gold(&pos, true, false, 0), 50_000);
        assert_eq!(available_gold(&pos, true, false, 70_000), 70_000 + 50_000);
        pos.g.pregame.free_cash = 20_000;
        assert_eq!(available_gold(&pos, true, true, 0), 100_000);
        assert_eq!(available_gold(&pos, true, false, 70_000), 50_000 + 20_000 + 50_000);
        pos.g.pregame.flags &= !pg::ALLOW_UNDERDOG_SPENDING;
        pos.g.pregame.free_cash = 0;
        assert_eq!(available_gold(&pos, false, false, 0), 150_000);
    }

    /// `swap_team` after the overdog's answer (the engine test's away overdog, then home): the
    /// other team's gold is set and its dialog shown; with both answered the step leaves.
    #[test]
    fn the_first_answer_asks_the_other_team() {
        let mut c = ctx();
        c.pos.g.pregame.treasury = [0, 120_000];
        c.pos.g.pregame.petty_cash_from_tv_diff = [100_000, 0];
        // The away team (the overdog) was asked first, from its treasury.
        let mut e = waiting(AWAY, None, Some(120));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut fx), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME], e.phase), (HOME, 100, PH_GOLD_HOME | PH_GOLD_AWAY));
        assert!(fx.pushed().is_empty() && fx.published(0).is_none());
        // Parallel or INDUCEMENTS_ALWAYS_USE_TREASURY: the treasury, unlimited.
        let mut e = waiting(AWAY, None, Some(120)).with(PARALLEL, 1);
        command(&mut c, &mut e, &nothing(), &mut Fx::new());
        assert_eq!(e.p[GOLD_HOME], 0);
    }

    /// `show_dialog`: a team that cannot afford the cheapest inducement gets no dialog, and the
    /// step leaves at once.
    #[test]
    fn a_team_that_cannot_afford_anything_is_not_asked() {
        let mut c = ctx();
        c.pos.g.pregame.min_inducement_cost = [20_000, 20_000];
        let mut e = waiting(HOME, Some(0), None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut fx), Flow::Next);
        assert_eq!((e.p[PHASE], e.p[GOLD_AWAY], e.phase & PH_GOLD_AWAY), (DONE, 0, PH_GOLD_AWAY));
    }

    /// `leave_step`: the opening kick-off with the coin, the two inducement windows (the
    /// higher team value first), RIOTOUS_ROOKIES, PRAYERS; Bribery and Corruption granted; the
    /// team values and no prayers published.
    #[test]
    fn the_second_answer_leaves_the_step() {
        let mut c = ctx();
        c.pos.g.pregame.team_value = [1_000_000, 1_300_000];
        c.pos.g.pregame.flags |= pg::BRIBERY_AND_CORRUPTION_AWAY;
        let mut e = waiting(HOME, Some(300), Some(0));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut fx), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
        let s = fx.pushed();
        assert_eq!(s.len(), 22 + 5 + 5 + 2);
        assert_eq!((s[0].step, s[1].step, s[2].step), (StepId::CoinChoice, StepId::ReceiveChoice, StepId::InitKickoff));
        assert_eq!(s[22].step, StepId::InitInducement);
        // Away has the higher team value: its window first.
        assert_eq!((s[22].p[init_inducement::HOME_TEAM], s[27].p[init_inducement::HOME_TEAM]), (0, 1));
        assert_eq!(s[22].p[init_inducement::PHASE] - 1, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED);
        assert_eq!((s[32].step, s[33].step), (StepId::RiotousRookies, StepId::Prayers));
        assert_eq!((c.pos.turn[0].bribery_left, c.pos.turn[1].bribery_left), (0, 1));
        let p: Vec<(ParamKey, i32)> = (0..4).map(|i| fx.published(i).map(|p| (p.key, p.v)).unwrap()).collect();
        assert_eq!(
            p,
            [
                (ParamKey::TvHome, 1_000_000),
                (ParamKey::TvAway, 1_300_000),
                (ParamKey::PrayersBoughtHome, 0),
                (ParamKey::PrayersBoughtAway, 0)
            ]
        );
        // Equal team values: the away team's window first (`new_tv_home > new_tv_away` is false).
        let mut c = ctx();
        let mut e = waiting(AWAY, Some(0), Some(0));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut fx), Flow::Next);
        assert_eq!(fx.pushed()[22].p[init_inducement::HOME_TEAM], 0);
        assert_eq!(fx.pushed()[11].step, StepId::KickoffScatterRoll);
    }

    /// A purchase of `(type, count)` pairs for the home (`true`) or away team.
    fn buy(home: bool, items: &[(usize, i8)]) -> Action {
        let squares: Vec<crate::geom::Coord> = items.iter().map(|&(k, n)| crate::geom::Coord::new(k as i8, n)).collect();
        Action { kind: act::BUY_INDUCEMENTS, a: 0, b: home as i16, path: Path::from_slice(&squares).unwrap() }
    }

    /// The engine test's costs (the factory defaults): bribes 100k, prayers 50k, extra team
    /// training 100k, wizard 150k, Master Chef 300k, Biased Referee 120k, mascot 30k.
    fn priced() -> Ctx<SeededDice> {
        let mut c = ctx();
        let mut costs = [0u16; ity::N];
        for (k, v) in [
            (ity::BRIBES, 100),
            (ity::PRAYERS, 50),
            (ity::EXTRA_TEAM_TRAINING, 100),
            (ity::WIZARD, 150),
            (ity::HALFLING_MASTER_CHEF, 300),
            (ity::BIASED_REF, 120),
            (ity::TEAM_MASCOT, 30),
            (ity::JOSEF_BUGMAN, 100),
        ] {
            costs[k] = v;
        }
        c.pos.g.pregame.costs = [costs, costs];
        c
    }

    /// `both_sides_submitting_advances_to_next_step`, `purchase_tracks_used_gold_and_leaves_the_treasury_alone`,
    /// `empty_hire_lists_behave_as_before`: the underdog's bribe joins its set (AVOID_BAN 1) and
    /// costs 100k; the step leaves with the team value + the used gold published.
    #[test]
    fn a_purchase_joins_the_set_and_is_charged() {
        let mut c = priced();
        c.pos.g.pregame.team_value = [1_000_000, 1_300_000];
        c.pos.g.pregame.treasury = [500_000, 0];
        let mut e = waiting(HOME, Some(300), Some(0));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::BRIBES, 1)]), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].bribes, c.pos.turn[0].bribes_used, c.pos.turn[1].bribes), (1, 0, 0));
        assert_eq!(e.p[USED_HOME], 100);
        assert_eq!(c.pos.g.pregame.treasury, [500_000, 0]);
        assert_eq!(fx.published(0).map(|p| (p.key, p.v)), Some((ParamKey::TvHome, 1_100_000)));
        assert_eq!(fx.published(1).map(|p| (p.key, p.v)), Some((ParamKey::TvAway, 1_300_000)));
        // The new team values order the windows: 1,100,000 < 1,300,000, the away team first.
        assert_eq!(fx.pushed()[22].p[init_inducement::HOME_TEAM], 0);
    }

    /// StepBuyInducements.java `handleTeamInducements` (:178-183): a purchase that costs more
    /// than the team's available gold throws "spent more gold than should be available"; the
    /// fast step refuses it with nothing changed. Exactly the gold is taken; a team whose gold is
    /// not set (a null `availableInducementGold`) is refused too.
    #[test]
    fn a_purchase_over_the_available_gold_is_refused() {
        let mut fx = Box::new(Fx::new());
        // 2 bribes = 200k against 150k.
        let mut c = priced();
        let mut e = waiting(HOME, Some(150), Some(0));
        let before = e;
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::BRIBES, 2)]), &mut fx), Flow::Unported);
        assert_eq!((e.p, e.phase), (before.p, before.phase));
        assert_eq!(c.pos.turn[0].bribes, 0);
        // 150k of 150k is taken.
        let mut c = priced();
        let mut e = waiting(HOME, Some(150), Some(0));
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::WIZARD, 1)]), &mut fx), Flow::Next);
        assert_eq!(e.p[USED_HOME], 150);
        // The away team's purchase while only the home gold is set.
        let mut c = priced();
        let mut e = waiting(HOME, Some(300), None);
        assert_eq!(command(&mut c, &mut e, &buy(false, &[(ity::BRIBES, 1)]), &mut fx), Flow::Unported);
    }

    /// `prayers_purchase_tracked_separately_from_inducement_set`, `prayers_purchase_value_is_taken_as_sent`,
    /// `leave_step_publishes_prayers_bought_parameters`: prayers are charged (2 × 50k) and leave
    /// the set as the prayers bought, published at the leave.
    #[test]
    fn prayers_are_charged_and_published() {
        let mut c = priced();
        let mut e = waiting(HOME, Some(300), Some(0));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::PRAYERS, 2)]), &mut fx), Flow::Next);
        assert_eq!(e.p[USED_HOME], 100);
        assert_eq!(e.p[PARALLEL] >> PRAYERS_HOME_SHIFT & PRAYERS_MASK, 2);
        assert_eq!(fx.published(2).map(|p| (p.key, p.v)), Some((ParamKey::PrayersBoughtHome, 2)));
        assert_eq!(fx.published(3).map(|p| (p.key, p.v)), Some((ParamKey::PrayersBoughtAway, 0)));
        // A count as sent (4); the away team's bits.
        let mut c = priced();
        let mut e = waiting(AWAY, Some(0), Some(500));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &buy(false, &[(ity::PRAYERS, 4)]), &mut fx), Flow::Next);
        assert_eq!(fx.published(3).map(|p| (p.key, p.v)), Some((ParamKey::PrayersBoughtAway, 4)));
        assert_eq!(e.p[USED_AWAY], 200);
    }

    /// `get_available_gold` of the second team adds the first team's spend above the free cash
    /// (`underdog_is_asked_second_with_petty_cash_plus_capped_treasury` with a purchase): the
    /// overdog's 150k wizard raises the underdog's petty cash.
    #[test]
    fn the_first_teams_spend_raises_the_second_teams_gold() {
        let mut c = priced();
        c.pos.g.pregame.petty_cash_from_tv_diff = [100_000, 0];
        c.pos.g.pregame.treasury = [80_000, 400_000];
        let mut e = waiting(AWAY, None, Some(400));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &buy(false, &[(ity::WIZARD, 1)]), &mut fx), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME], e.p[USED_AWAY]), (HOME, 150 + 100 + 50, 150));
        assert_eq!((c.pos.turn[1].wizards, c.pos.turn[1].inducements & ind::SPELL_OR_ROCK), (1, ind::SPELL_OR_ROCK));
        assert_eq!(c.pos.turn[0].wizards, -1);
    }

    /// `apply_purchase` builds the command's set with `add_inducement` (the last of a repeated
    /// type) and the rules read it as `convert::turn_data` does: the words of each usage.
    #[test]
    fn the_set_is_held_as_the_rules_read_it() {
        let mut c = priced();
        let mut e = waiting(HOME, Some(900), Some(0));
        let items = [
            (ity::HALFLING_MASTER_CHEF, 1),
            (ity::BIASED_REF, 1),
            (ity::EXTRA_TEAM_TRAINING, 3),
            (ity::EXTRA_TEAM_TRAINING, 2),
            (ity::TEAM_MASCOT, 1),
        ];
        assert_eq!(command(&mut c, &mut e, &buy(true, &items), &mut Box::new(Fx::new())), Flow::Next);
        let td = c.pos.turn[0];
        assert_eq!((td.chefs, td.argue_bonus, td.biased_refs), (1, 1, 1));
        assert_eq!(c.pos.g.extra_rerolls, [2, 0]);
        assert_eq!(td.inducements, ind::MASCOT | ind::CONDITIONAL_REROLL | ind::REROLL_CHEERING_FANS);
        assert_eq!(e.p[USED_HOME], 300 + 120 + 200 + 30);
        // Each other type's words.
        let mut pos = Position::blank();
        let mut counts = [-1i16; ity::N];
        for (k, n) in [
            (ity::BLOODWEISER_BABES, 2),
            (ity::BUGMANS_XXXXXX, 1),
            (ity::TEMP_CHEERLEADER, 2),
            (ity::PART_TIME_COACH, 1),
            (ity::WANDERING_APOTHECARIES, 1),
            (ity::PLAGUE_DOCTOR, 2),
            (ity::RIOTOUS_ROOKIES, 1),
            (ity::WEATHER_MAGE, 1),
            (ity::BRETONNIAN_PASTRIES, 1),
            (ity::THROW_A_ROCK, 1),
            (ity::STAR_PLAYERS, 2),
            (ity::MERCENARIES, 1),
        ] {
            counts[k] = n;
        }
        assert!(add_to_set(&mut pos, false, &counts));
        let td = pos.turn[1];
        assert_eq!((td.ko_recovery_bonus, td.add_cheerleaders, td.add_coaches, td.rocks, td.wizards), (3, 2, 1, 1, -1));
        assert_eq!(td.inducements, ind::REGENERATION | ind::WEATHER | ind::KNOCKOUT_RESERVE | ind::SPELL_OR_ROCK);
        assert_eq!((pos.g.extra_apothecaries, pos.g.extra_plague_doctors), ([0, 1], [0, 2]));
        assert_eq!(pos.g.pregame.flags & (pg::ADD_LINEMEN_HOME | pg::ADD_LINEMEN_AWAY), pg::ADD_LINEMEN_AWAY);
        assert_eq!(pos.turn[0], Position::blank().turn[0]);
    }

    /// `a_bought_josef_bugman_is_replaced_from_the_dwarfen_wisdom_switch_on`: the leave replaces
    /// a bought Josef Bugman by Bugman's XXXXXX (KO recovery +1) and Dwarfen Wisdom (a re-setup
    /// use); the other team's set is untouched.
    #[test]
    fn a_bought_josef_bugman_is_replaced_at_the_leave() {
        let mut c = priced();
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::JOSEF_BUGMAN, 1)]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.pos.turn[0].ko_recovery_bonus, c.pos.turn[0].inducements), (1, ind::RESETUP));
        assert_eq!((c.pos.turn[1].ko_recovery_bonus, c.pos.turn[1].inducements), (0, 0));
        assert_eq!(e.p[PARALLEL] & (JOSEF_HOME | JOSEF_AWAY), JOSEF_HOME);
    }

    /// (m37 ledger) The skill Bugman's XXXXXX (`canReRollOnesOnKORecovery`): Java's
    /// `StepBuyInducements` grants a team with such a player the first inducement type with
    /// REROLL_ONES_ON_KOS, and from DWARFEN_WISDOM on (upstream 0909 `InducementCollection`, the
    /// fast core's revision) no type has that usage, so the leave grants nothing for him: no KO
    /// recovery bonus, no inducement, for either team. engine: step_buy_inducements.rs
    /// `grant_special_rule_inducements` (the DWARFEN_WISDOM branch).
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/special/BugmansXXXXXX.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/start/StepBuyInducements.java
    #[test]
    fn a_bugmans_xxxxxx_player_grants_no_inducement_at_the_leave() {
        let mut c = ctx();
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::BugmansXXXXXX);
        c.pos.players[3].set_skills(skills);
        c.pos.players[crate::board::TEAM_SLOTS + 3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(crate::props::prop::CAN_RE_ROLL_ONES_ON_K_O_RECOVERY));
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
        let blank = Position::blank();
        assert_eq!((c.pos.turn[0], c.pos.turn[1]), (blank.turn[0], blank.turn[1]));
    }

    /// A bought Bribery and Corruption ("briberyAndCorruption", REROLL_ARGUE, priced at
    /// `inducementDummy`) is its uses (`convert::turn_data`'s first REROLL_ARGUE inducement);
    /// `grant_special_rule_inducements` at the leave replaces it with one use
    /// (`add_inducement` replaces a type it holds).
    #[test]
    fn a_bought_bribery_and_corruption_is_its_uses() {
        let mut c = priced();
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &buy(true, &[(ity::BRIBERY_AND_CORRUPTION, 2)]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.pos.turn[0].bribery_left, c.pos.turn[1].bribery_left), (2, 0));
        let mut pos = Position::blank();
        let mut counts = [-1i16; ity::N];
        counts[ity::BRIBERY_AND_CORRUPTION] = 3;
        assert!(add_to_set(&mut pos, false, &counts));
        assert_eq!((pos.turn[0].bribery_left, pos.turn[1].bribery_left), (0, 3));
    }

    /// What a purchase does not play: a count of 0, an unheld cost, two mascots, a Josef Bugman
    /// with Bugman's XXXXXX; nothing changes.
    #[test]
    fn the_purchases_not_played_change_nothing() {
        let mut c = priced();
        c.pos.g.pregame.costs[0][ity::WIZARD] = ity::UNHELD;
        for items in [
            &[(ity::BRIBES, 0)][..],
            &[(ity::WIZARD, 1)],
            &[(ity::TEAM_MASCOT, 2)],
            &[(ity::JOSEF_BUGMAN, 1), (ity::BUGMANS_XXXXXX, 1)],
            &[(ity::PRAYERS, 16)],
        ] {
            let mut e = waiting(HOME, Some(300), Some(0));
            let (before_e, before_pos) = (e, c.pos);
            assert_eq!(command(&mut c, &mut e, &buy(true, items), &mut Fx::new()), Flow::Unported, "{items:?}");
            assert_eq!(e, before_e);
            assert!(c.pos.turn == before_pos.turn && c.pos.g == before_pos.g);
        }
        // A wizard is held for the away team (its cost is; 150k of its 300k gold).
        let mut e = waiting(HOME, Some(300), Some(300));
        assert_eq!(command(&mut c, &mut e, &buy(false, &[(ity::WIZARD, 1)]), &mut Box::new(Fx::new())), Flow::Next);
    }

    /// A purchase, any other command, and a step that is not at a dialog are not played; gold
    /// that is no whole thousand is not held.
    #[test]
    fn what_is_not_played() {
        let mut c = ctx();
        let mut e = waiting(HOME, Some(0), None);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        let mut e = waiting(INIT, None, None);
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut Fx::new()), Flow::Unported);
        // `start` with a gold already set, or past INIT, is not played; nothing changes.
        for mut e in [waiting(INIT, Some(0), None), waiting(HOME, None, None)] {
            e.phase |= INIT_OVERDOG_SPENDING;
            let before = e;
            crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut e, &mut Fx::new()));
            assert_eq!(e, before);
        }
        c.pos.g.pregame.treasury = [0, 12_345];
        c.pos.g.pregame.flags |= pg::ALWAYS_USE_TREASURY;
        let mut e = waiting(HOME, Some(0), None);
        let before = e;
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut Fx::new()), Flow::Unported);
        assert_eq!(e, before);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::TvHome, v: 1 }), Recv::Pass);
    }

    // `start` (`init`), F12.27: the standalone start's entry.

    fn start_ctx(petty: [i32; 2], treasury: [i32; 2]) -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.g.pregame.petty_cash_from_tv_diff = petty;
        c.pos.g.pregame.treasury = treasury;
        c
    }

    fn init_entry(bits: u8) -> Entry {
        let mut e = Entry::new(StepId::BuyInducements);
        e.phase = bits;
        e
    }

    const DEFAULT: u8 = init_bits(true, false, false, true);

    /// `inducements_disabled_skips_to_next_step`: DONE and the leave, no gold set.
    #[test]
    fn inducements_off_leaves_at_once() {
        let mut c = start_ctx([100_000, 0], [0, 0]);
        let mut e = init_entry(init_bits(false, false, false, true));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
        assert_eq!(e.phase, 0);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::TvHome));
        assert_eq!(c.dice.calls, 0);
    }

    /// `equal_tv_no_treasury_spending_skips_to_next_step`: both golds 0, the leave.
    #[test]
    fn equal_values_leave_with_both_golds_zero() {
        let mut c = start_ctx([0, 0], [10_000, 20_000]);
        let mut e = init_entry(DEFAULT);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME], e.p[GOLD_AWAY]), (DONE, 0, 0));
        assert_eq!(e.phase, PH_GOLD_HOME | PH_GOLD_AWAY);
        // The opening kick-off with the coin toss is on the push list.
        assert!(fx.pushed().iter().any(|x| x.step == StepId::CoinChoice));
    }

    /// `overdog_is_asked_first_from_its_treasury`, `overdog_with_no_gold_is_still_shown_its_dialog`:
    /// the team without petty cash waits at its dialog with its treasury.
    #[test]
    fn the_overdog_is_asked_first() {
        for (petty, treasury, phase, gold) in [
            ([100_000, 0], [0, 30_000], AWAY, (GOLD_AWAY, 30)),
            ([5_000, 0], [0, 0], AWAY, (GOLD_AWAY, 0)),
            ([0, 70_000], [40_000, 0], HOME, (GOLD_HOME, 40)),
        ] {
            let mut c = start_ctx(petty, treasury);
            let mut e = init_entry(DEFAULT);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(e.p[PHASE], phase);
            assert_eq!(e.p[gold.0], gold.1);
            assert_eq!(e.p[PARALLEL], 0);
            assert!(fx.pushed().is_empty());
        }
    }

    /// Without overdog spending the overdog has 0 gold; with equal values and free cash the home
    /// team goes first in parallel mode with free cash and treasury.
    #[test]
    fn spending_rules_of_the_first_dialog() {
        let mut c = start_ctx([100_000, 0], [0, 30_000]);
        let mut e = init_entry(init_bits(true, false, false, false));
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[GOLD_AWAY], 0);
        let mut c = start_ctx([0, 0], [20_000, 0]);
        c.pos.g.pregame.free_cash = 50_000;
        let mut e = init_entry(init_bits(true, false, false, false));
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[PARALLEL], e.p[GOLD_HOME]), (HOME, 1, 70));
    }

    /// The first team cannot afford the cheapest inducement: `swap_team` to the other team, and
    /// DONE when that one cannot either.
    #[test]
    fn an_unaffordable_dialog_swaps_the_team() {
        let mut c = start_ctx([100_000, 0], [0, 0]);
        c.pos.g.pregame.min_inducement_cost = [20_000, 20_000];
        let mut e = init_entry(DEFAULT);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME]), (HOME, 100));
        c.pos.g.pregame.min_inducement_cost = [200_000, 200_000];
        let mut e = init_entry(DEFAULT);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
    }

    /// The one step end to end: `start` asks the overdog, its purchase is charged and raises
    /// the underdog's gold, the underdog's answer leaves with the used gold published.
    #[test]
    fn the_start_and_a_purchase_are_one_step() {
        let mut c = priced();
        c.pos.g.pregame.petty_cash_from_tv_diff = [100_000, 0];
        c.pos.g.pregame.treasury = [0, 400_000];
        c.pos.g.pregame.team_value = [1_000_000, 1_100_000];
        let mut e = init_entry(DEFAULT);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_AWAY]), (AWAY, 400));
        assert_eq!(command(&mut c, &mut e, &buy(false, &[(ity::WIZARD, 1)]), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME]), (HOME, 100 + 150));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut fx), Flow::Next);
        assert_eq!(fx.published(1).map(|p| (p.key, p.v)), Some((ParamKey::TvAway, 1_250_000)));
    }

    // The hires (the engine tests' `hire_game`: both teams with `test_hire_roster`'s star
    // "griff" (Griff Oberwald, 280k), the mercenary lineman (50k + 30k) and, for the staff test,
    // the staff member "coach" (Infamous Coach, 100k); the extra skill 50k).

    use crate::board::{Slot, TEAM_SLOTS};
    use crate::geom::{Coord, RSV_AWAY_X, RSV_HOME_X};
    use crate::players::{hire_key, name_key, Raise};
    use crate::pstate::{PState, RESERVE};
    use crate::state::SkillSet;

    fn griff() -> PlayerData {
        let mut s = SkillSet::EMPTY;
        s.insert(SkillId::Block);
        s.insert(SkillId::Dodge);
        let mut d = PlayerData::new([7, 4, 2, 4, 9], s, crate::props::PropSet::EMPTY);
        d.star = true;
        d
    }

    fn merc_lineman() -> PlayerData {
        let mut s = SkillSet::EMPTY;
        s.insert(SkillId::Loner);
        let mut d = PlayerData::new([6, 3, 3, 4, 9], s, crate::props::PropSet::EMPTY);
        d.loner = 4;
        d
    }

    fn coach() -> PlayerData {
        PlayerData::new([0, 0, 0, 0, 0], SkillSet::EMPTY, crate::props::PropSet::EMPTY)
    }

    /// Both teams' candidates: griff, the mercenary lineman, the coach.
    fn hire_ctx() -> Ctx<SeededDice> {
        let mut c = ctx();
        let mut r = Raise::NONE;
        for t in 0..2 {
            let h = &mut r.hires;
            h.held[t] = true;
            h.n[t] = 3;
            for (i, (kind, id, name, cost, d)) in [
                (hire::STAR, "griff", "Griff Oberwald", 280, griff()),
                (hire::MERCENARY, "lineman", "Human Lineman", 80, merc_lineman()),
                (hire::STAFF, "coach", "Infamous Coach", 100, coach()),
            ]
            .into_iter()
            .enumerate()
            {
                h.kind[t][i] = kind;
                h.key[t][i] = hire_key(id.as_bytes());
                h.name[t][i] = name_key(name.as_bytes());
                h.cost[t][i] = cost;
                h.trainable[t][i] = 9 + i as u8;
                // (m37 lane T r16) A held candidate's categories are known (a star's 0).
                h.categories[t][i] = if kind == hire::STAR { 0 } else { 1 };
                h.data[t][i] = d;
                h.hireable[t][i] = true;
            }
        }
        r.hires.merc_skill_cost = 50;
        // The home team can raise (no candidate): its raise slot follows its players.
        r.held[0] = true;
        r.slot[0] = 0;
        c.pos.players.set_raise(r);
        c
    }

    /// The command of the engine tests' `hire`: the hires as the bridge maps them, after the
    /// purchases (none here: the STAR / LONER / STAFF counts leave no word).
    fn hire_cmd(home: bool, hires: &[(i8, Option<SkillId>, &str)]) -> Action {
        let mut squares = std::vec::Vec::new();
        for &(code, skill, id) in hires {
            let key = hire_key(id.as_bytes());
            squares.push(Coord::new(HIRE_X + code, skill.map_or(0, |s| s as u8 as i8)));
            squares.push(Coord::new(key as u8 as i8, (key >> 8) as u8 as i8));
        }
        Action { kind: act::BUY_INDUCEMENTS, a: 0, b: home as i16, path: Path::from_slice(&squares).unwrap() }
    }

    /// `hiring_one_star_player`: gold = the position's cost; the player takes the team's next
    /// slot as a RESERVE in its box; the table holds him and his Intensive Training count. The
    /// path squares are read back as written (`purchase_counts` skips the hire squares).
    #[test]
    fn hiring_one_star_player() {
        let mut c = hire_ctx();
        let mut e = waiting(HOME, Some(300), Some(0));
        let a = hire_cmd(true, &[(hcode::STAR, None, "griff")]);
        assert_eq!(purchase_counts(&a), Some([-1; ity::N]));
        assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(e.p[USED_HOME], 280);
        assert_eq!(c.pos.g.team_players, [1, 0]);
        assert_eq!(c.pos.players[0], griff());
        assert_eq!(c.pos.board.state(0), Some(PState(RESERVE)));
        assert_eq!(c.pos.board.coord(0), Coord::new(RSV_HOME_X, 0));
        let h = &c.pos.players.raise().hires;
        assert_eq!((h.trainable_slots[0], h.kind_slots[0], h.name_slots[0]), (9, hire::STAR, name_key(b"Griff Oberwald")));
        assert_eq!(c.pos.players.raise().slot[0], 1);
        assert_eq!(c.pos.g.mvp_ineligible, [1, 0]);
        // The next one goes below him in the box.
        let mut c2 = c;
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c2, &mut e, &hire_cmd(true, &[(hcode::STAFF, None, "coach")]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c2.pos.board.coord(1), c2.pos.players[1]), (Coord::new(RSV_HOME_X, 1), coach()));
    }

    /// `hiring_a_mercenary_without_an_extra_skill`, `hiring_mercenaries_with_an_extra_skill`:
    /// position cost + the extra cost (80k), + the skill cost (50k) for an extra skill, which the
    /// player then has (his Intensive Training count no longer known); a second mercenary of the
    /// same position takes the next slot.
    #[test]
    fn hiring_mercenaries_with_an_extra_skill() {
        let mut c = hire_ctx();
        let mut e = waiting(HOME, Some(300), Some(0));
        let a = hire_cmd(true, &[(hcode::MERCENARY_SKILL, Some(SkillId::Block), "lineman"), (hcode::MERCENARY, None, "lineman")]);
        assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(e.p[USED_HOME], 80 + 50 + 80);
        assert!(c.pos.players[0].has_skill(SkillId::Block) && c.pos.players[0].has_skill(SkillId::Loner));
        assert_eq!(c.pos.players[1], merc_lineman());
        let h = &c.pos.players.raise().hires;
        assert_eq!((h.trainable_slots[0], h.trainable_slots[1], h.kind_slots[0]), (crate::players::TRAINABLE_UNKNOWN, 10, 0));
        // The count the conversion worked out for the extra skill (`Hires::merc_drop`,
        // `merc_keep`): one fewer, or the same.
        for (drop, want) in [(true, 9), (false, 10)] {
            let mut c = hire_ctx();
            let mut raise = *c.pos.players.raise();
            for i in 0..raise.hires.n[0] as usize {
                if drop {
                    raise.hires.merc_drop[0][i].insert(SkillId::Block);
                } else {
                    raise.hires.merc_keep[0][i].insert(SkillId::Block);
                }
            }
            c.pos.players.set_raise(raise);
            let mut e = waiting(HOME, Some(300), Some(0));
            let a = hire_cmd(true, &[(hcode::MERCENARY_SKILL, Some(SkillId::Block), "lineman")]);
            assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Next);
            assert_eq!(c.pos.players.raise().hires.trainable_slots[0], want);
        }
        // `Player::add_skill` of a skill he has adds nothing (and is charged).
        let mut c = hire_ctx();
        let mut e = waiting(HOME, Some(300), Some(0));
        let a = hire_cmd(true, &[(hcode::MERCENARY_SKILL, Some(SkillId::Loner), "lineman")]);
        assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((e.p[USED_HOME], c.pos.players[0]), (130, merc_lineman()));
        assert_eq!(c.pos.players.raise().hires.trainable_slots[0], 10);
    }

    /// `merc_skill`: a skill is added without a value; Animosity (read as "all" without one) and
    /// Loner (its value) are refused.
    #[test]
    fn a_mercenarys_extra_skill() {
        let d = merc_skill(&merc_lineman(), SkillId::Guard).unwrap();
        assert!(d.has_skill(SkillId::Guard) && d.has_skill(SkillId::Loner));
        assert_eq!(merc_skill(&coach(), SkillId::Animosity), None);
        assert_eq!(merc_skill(&coach(), SkillId::Loner), None);
        assert_eq!(merc_skill(&merc_lineman(), SkillId::Loner), Some(merc_lineman()));
    }

    /// `hiring_a_mercenary_without_an_extra_skill` with a mercenary that raises infected players
    /// (`allowsRaisingLineman`): joins a match that has such a player already (its raise
    /// candidates are held); unported in one that has none (they would change).
    #[test]
    fn a_hire_that_raises_infected_players() {
        let mut plague = crate::props::PropSet::EMPTY;
        let p = crate::props::prop::ALLOWS_RAISING_LINEMAN;
        plague.0[p.0 as usize >> 6] |= 1 << (p.0 as usize & 63);
        for already in [false, true] {
            let mut c = hire_ctx();
            let mut r = *c.pos.players.raise();
            for t in 0..2 {
                r.hires.data[t][1].set_temp_props(plague);
            }
            c.pos.players.set_raise(r);
            if already {
                away_with_griff(&mut c, 1, 1);
                c.pos.players[TEAM_SLOTS].set_temp_props(plague);
            }
            let mut e = waiting(HOME, Some(300), Some(0));
            let a = hire_cmd(true, &[(hcode::MERCENARY, None, "lineman")]);
            let want = if already { Flow::Next } else { Flow::Unported };
            assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), want, "{already}");
            if already {
                assert!(c.pos.players[0].has_prop(p));
            }
        }
    }

    /// Away with `n` players (slot 32 + k), griff at slot 32 + `at`, each other player's MA his
    /// slot (to see them move), all RESERVES in the box.
    fn away_with_griff(c: &mut Ctx<SeededDice>, n: usize, at: usize) {
        let mut r = *c.pos.players.raise();
        for k in 0..n {
            let s = TEAM_SLOTS + k;
            c.pos.players[s] = if k == at { griff() } else { merc_lineman() };
            if k != at {
                c.pos.players[s].stats[crate::state::stat::MA] = s as i8;
            }
            r.hires.trainable_slots[s] = s as u8;
            if k == at {
                r.hires.kind_slots[s] = hire::STAR;
                r.hires.name_slots[s] = name_key(b"Griff Oberwald");
            }
            // Griff and the last player are no MVP (to see the mask close up).
            if k == at || k + 1 == n {
                c.pos.g.mvp_ineligible[1] |= 1 << k;
            }
            c.pos.board.set_state(s as Slot, PState(RESERVE));
            crate::injury::put_into_box(&mut c.pos, s as Slot);
        }
        c.pos.g.team_players[1] = n as u8;
        c.pos.players.set_raise(r);
    }

    /// `a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams`: the other team's
    /// star leaves (its later players move down a slot), the hiring team does not get him, and
    /// his cost is charged all the same.
    #[test]
    fn a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams() {
        let mut c = hire_ctx();
        away_with_griff(&mut c, 3, 1);
        // (m37 lane T r16) Every away player has nothing temporary (his `zap_plain` bit).
        let mut r = *c.pos.players.raise();
        r.zap_plain |= 0b111 << TEAM_SLOTS;
        c.pos.players.set_raise(r);
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &hire_cmd(true, &[(hcode::STAR, None, "griff")]), &mut Box::new(Fx::new())), Flow::Next);
        // The player moved down keeps his bit (his temporaries stay known); the emptied slot has none.
        let r = c.pos.players.raise();
        assert_eq!((r.zap_plain >> TEAM_SLOTS & 0b111, r.temps_known(TEAM_SLOTS as Slot + 1)), (0b011, true));
        assert_eq!(e.p[USED_HOME], 280);
        assert_eq!(c.pos.g.team_players, [0, 2]);
        let s = TEAM_SLOTS;
        assert_eq!((c.pos.players[s].stats[0], c.pos.players[s + 1].stats[0]), (s as i8, s as i8 + 2));
        assert_eq!(c.pos.players[s + 2], PlayerData::EMPTY);
        // The moved player keeps his square, state and stamp.
        assert_eq!(c.pos.board.coord(s as Slot + 1), Coord::new(RSV_AWAY_X, 2));
        assert_eq!(c.pos.board.state(s as Slot + 1), Some(PState(RESERVE)));
        assert_eq!((c.pos.board.coord(s as Slot + 2), c.pos.board.state(s as Slot + 2)), (Coord::NONE, None));
        assert_eq!(c.pos.board.check(), Ok(()));
        let h = &c.pos.players.raise().hires;
        assert_eq!((h.trainable_slots[s + 1], h.kind_slots[s + 1], h.kind_slots[s + 2]), (s as u8 + 2, 0, 0));
        assert_eq!(c.pos.board.state(0), None);
        assert_eq!(c.pos.g.mvp_ineligible, [0, 0b10]);
    }

    /// `infamous_staff_join_and_are_lost_to_both_when_hired_twice`: the same for a staff member
    /// (the type INFAMOUS_STAFF, matched by name).
    #[test]
    fn infamous_staff_join_and_are_lost_to_both_when_hired_twice() {
        let mut c = hire_ctx();
        let mut e = waiting(AWAY, Some(300), Some(300));
        e.p[PHASE] = AWAY;
        assert_eq!(command(&mut c, &mut e, &hire_cmd(false, &[(hcode::STAFF, None, "coach")]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.pos.g.team_players, e.p[USED_AWAY]), ([0, 1], 100));
        assert_eq!(c.pos.players.raise().hires.kind_slots[TEAM_SLOTS], hire::STAFF);
        let mut e = waiting(HOME, Some(300), Some(300));
        assert_eq!(command(&mut c, &mut e, &hire_cmd(true, &[(hcode::STAFF, None, "coach")]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.pos.g.team_players, e.p[USED_HOME]), ([0, 0], 100));
        assert_eq!(c.pos.board.state(TEAM_SLOTS as Slot), None);
    }

    /// `a_star_both_teams_hire_plays_for_both_when_allowed`: with ALLOW_STAR_ON_BOTH_TEAMS both
    /// teams field him.
    #[test]
    fn a_star_both_teams_hire_plays_for_both_when_allowed() {
        let mut c = hire_ctx();
        away_with_griff(&mut c, 1, 0);
        let mut r = *c.pos.players.raise();
        r.hires.both[0] = true;
        c.pos.players.set_raise(r);
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &hire_cmd(true, &[(hcode::STAR, None, "griff")]), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.pos.g.team_players, [1, 1]);
        assert_eq!((c.pos.players[0], c.pos.players[TEAM_SLOTS]), (griff(), griff()));
    }

    /// Not played (nothing changes): a position that is no candidate, a team whose candidates are
    /// not held, a full team, hire squares out of form, an extra skill on a star.
    #[test]
    fn hires_that_are_not_played() {
        let unknown = hire_cmd(true, &[(hcode::STAR, None, "nobody")]);
        let mut bad = hire_cmd(true, &[(hcode::STAR, None, "griff")]);
        bad.path = Path::from_slice(&bad.path.as_slice()[..1]).unwrap();
        let star_skill = hire_cmd(true, &[(hcode::MERCENARY_SKILL, Some(SkillId::Block), "griff")]);
        let griff_cmd = hire_cmd(true, &[(hcode::STAR, None, "griff")]);
        for (k, a) in [unknown, bad, star_skill, griff_cmd, griff_cmd].iter().enumerate() {
            let mut c = hire_ctx();
            let mut r = *c.pos.players.raise();
            match k {
                3 => r.hires.held[0] = false,
                // A candidate that is not hireable (a custom keyword the match lacks).
                4 => r.hires.hireable[0][0] = false,
                _ => {}
            }
            c.pos.players.set_raise(r);
            let mut e = waiting(HOME, Some(300), Some(0));
            let (before_e, before_g) = (e, c.pos.g);
            assert_eq!(command(&mut c, &mut e, a, &mut Fx::new()), Flow::Unported, "{k}");
            assert!(e == before_e && c.pos.g == before_g);
        }
        let mut c = hire_ctx();
        c.pos.g.team_players[0] = TEAM_SLOTS as u8;
        let mut e = waiting(HOME, Some(300), Some(0));
        assert_eq!(command(&mut c, &mut e, &hire_cmd(true, &[(hcode::STAR, None, "griff")]), &mut Fx::new()), Flow::Unported);
    }

    /// (m37 r15, a stated limit) A hire that would make a team that can raise 32 players strong
    /// is refused (its raise would be the 33rd player); the 31st is hired, the raise slot moving
    /// to slot 31; a team that cannot raise is filled to 32.
    #[test]
    fn a_hire_that_fills_a_raising_team_is_refused() {
        let griff_cmd = hire_cmd(true, &[(hcode::STAR, None, "griff")]);
        for (players, raising, played) in [(31u8, true, false), (30, true, true), (31, false, true)] {
            let mut c = hire_ctx();
            let mut r = *c.pos.players.raise();
            r.held[0] = raising;
            if raising {
                r.slot[0] = players as Slot;
            }
            c.pos.players.set_raise(r);
            c.pos.g.team_players[0] = players;
            let mut e = waiting(HOME, Some(300), Some(0));
            let flow = command(&mut c, &mut e, &griff_cmd, &mut Fx::new());
            assert_eq!(flow != Flow::Unported, played, "{players} {raising}");
            if played {
                assert_eq!(c.pos.g.team_players[0], players + 1);
                if raising {
                    assert_eq!(c.pos.players.raise().slot[0], players as Slot + 1);
                }
            }
        }
    }
}
