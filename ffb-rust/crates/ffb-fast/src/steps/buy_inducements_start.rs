//! bb2025 `StepBuyInducements::start`: `execute_step` in INIT (`init`,
//! `ffb-engine/src/step/bb2025/start/step_buy_inducements.rs`), for the standalone start of a
//! game (F12.27, `docs/fast/STANDALONE_START.md`).
//!
//! The step's commands, payload and leave are `buy_inducements.rs` (another branch owns that
//! file); this module is the step kind's `start` and re-exports the rest. Its private
//! `swap_team` and `leave_step` (nothing bought) are repeated here as they are there. When that
//! module ports `start` itself, `steps/mod.rs` maps the kind back to it and this file goes.
//!
//! Ported: `init` whole when nothing has been bought yet (the only way the step starts):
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
//! from `init_bits`) and cleared by `start` (no decision shows them).
//!
//! The no-purchase seam: with equal team values, free inducement cash 0 and
//! INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV off (the defaults), or with INDUCEMENTS off,
//! the step leaves without a dialog and without a die.
//!
//! Unported: gold that is no whole thousand or does not fit the payload word.

use crate::dice::Dice;
use crate::enums::{ParamKey, StepId};
use crate::machine::{Flow, Fx};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{opt, pg, Position};
use crate::steps::buy_inducements::{available_gold, AWAY, DONE, GOLD_AWAY, GOLD_HOME, HOME, INIT, PARALLEL, PHASE, PH_GOLD_AWAY, PH_GOLD_HOME};
use crate::steps::init_inducement;

pub use crate::steps::buy_inducements::{set_param, FIELDS, UNSET};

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

/// `start` = `execute_step` in INIT.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let bits = e.phase & INIT_MASK;
    e.phase &= !INIT_MASK;
    if e.p[PHASE] != INIT || e.phase & (PH_GOLD_HOME | PH_GOLD_AWAY) != 0 {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    if bits & INIT_NO_INDUCEMENTS != 0 {
        e.p[PHASE] = DONE;
        return leave_step(pos, e, fx);
    }
    let free_cash = pos.g.pregame.free_cash;
    let even = bits & INIT_EVEN_CTV != 0 || free_cash > 0;
    let petty = pos.g.pregame.petty_cash_from_tv_diff;
    let mut same_tv = false;
    let overdog_home = if petty[0] > 0 {
        e.p[PHASE] = AWAY;
        false
    } else if petty[1] > 0 {
        e.p[PHASE] = HOME;
        true
    } else if even {
        e.p[PHASE] = HOME;
        e.p[PARALLEL] = 1;
        same_tv = true;
        true
    } else {
        e.p[PHASE] = DONE;
        e.p[GOLD_HOME] = 0;
        e.p[GOLD_AWAY] = 0;
        e.phase |= PH_GOLD_HOME | PH_GOLD_AWAY;
        return leave_step(pos, e, fx);
    };
    let allow_spending = bits & INIT_OVERDOG_SPENDING != 0 || same_tv;
    // `show_dialog(overdog, free_cash, true, allow_spending)`: `get_available_gold` with the
    // unlimited treasury.
    let t = !overdog_home as usize;
    let available = if allow_spending { free_cash + pos.g.pregame.treasury[t] } else { 0 };
    if !set_gold(e, overdog_home, available) {
        return Flow::Unported;
    }
    if pos.g.pregame.min_inducement_cost[t] > available && !swap_team(pos, e) {
        return Flow::Unported;
    }
    if e.p[PHASE] == DONE {
        return leave_step(pos, e, fx);
    }
    // The dialog of the team whose phase it is.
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

/// `swap_team` (as `buy_inducements.rs` has it): to the team whose gold is not set yet, which
/// gets its dialog when it can afford the cheapest inducement; DONE otherwise. `false`: the
/// gold is not held.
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
    let unlimited = e.p[PARALLEL] != 0 || pg.flags & pg::ALWAYS_USE_TREASURY != 0;
    let available = available_gold(pos, to_home, unlimited, 0);
    e.p[PHASE] = if to_home { HOME } else { AWAY };
    if !set_gold(e, to_home, available) {
        return false;
    }
    if pg.min_inducement_cost[!to_home as usize] > available {
        e.p[PHASE] = DONE;
    }
    true
}

/// `leave_step` with nothing bought by either team (as `buy_inducements.rs` has it).
fn leave_step(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let new_tv_home = pos.g.pregame.team_value[0];
    let new_tv_away = pos.g.pregame.team_value[1];
    crate::seqs::kickoff(fx, true, pos.g.options & opt::ASK_FOR_KICK_AFTER_ROLL != 0);
    let first_home = new_tv_home > new_tv_away;
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, first_home, false);
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, !first_home, false);
    fx.push(&[Entry::new(StepId::RiotousRookies)]);
    fx.push(&[Entry::new(StepId::Prayers)]);
    for (t, bit) in [(0, pg::BRIBERY_AND_CORRUPTION_HOME), (1, pg::BRIBERY_AND_CORRUPTION_AWAY)] {
        if pos.g.pregame.flags & bit != 0 {
            pos.turn[t].bribery_left = 1;
        }
    }
    e.p[PHASE] = DONE;
    fx.publish(ParamKey::TvHome, new_tv_home);
    fx.publish(ParamKey::TvAway, new_tv_away);
    fx.publish(ParamKey::PrayersBoughtHome, 0);
    fx.publish(ParamKey::PrayersBoughtAway, 0);
    Flow::Next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;

    fn ctx(petty: [i32; 2], treasury: [i32; 2]) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.g.pregame.petty_cash_from_tv_diff = petty;
        c.pos.g.pregame.treasury = treasury;
        c
    }

    fn entry(bits: u8) -> Entry {
        let mut e = Entry::new(StepId::BuyInducements);
        e.phase = bits;
        e
    }

    const DEFAULT: u8 = init_bits(true, false, false, true);

    /// `inducements_disabled_skips_to_next_step`: DONE and the leave, no gold set.
    #[test]
    fn inducements_off_leaves_at_once() {
        let mut c = ctx([100_000, 0], [0, 0]);
        let mut e = entry(init_bits(false, false, false, true));
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
        assert_eq!(e.phase, 0);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::TvHome));
        assert_eq!(c.dice.calls, 0);
    }

    /// `equal_tv_no_treasury_spending_skips_to_next_step`: both golds 0, the leave.
    #[test]
    fn equal_values_leave_with_both_golds_zero() {
        let mut c = ctx([0, 0], [10_000, 20_000]);
        let mut e = entry(DEFAULT);
        let mut fx = Fx::new();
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
            let mut c = ctx(petty, treasury);
            let mut e = entry(DEFAULT);
            let mut fx = Fx::new();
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
        let mut c = ctx([100_000, 0], [0, 30_000]);
        let mut e = entry(init_bits(true, false, false, false));
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[GOLD_AWAY], 0);
        let mut c = ctx([0, 0], [20_000, 0]);
        c.pos.g.pregame.free_cash = 50_000;
        let mut e = entry(init_bits(true, false, false, false));
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[PARALLEL], e.p[GOLD_HOME]), (HOME, 1, 70));
    }

    /// The first team cannot afford the cheapest inducement: `swap_team` to the other team, and
    /// DONE when that one cannot either.
    #[test]
    fn an_unaffordable_dialog_swaps_the_team() {
        let mut c = ctx([100_000, 0], [0, 0]);
        c.pos.g.pregame.min_inducement_cost = [20_000, 20_000];
        let mut e = entry(DEFAULT);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[PHASE], e.p[GOLD_HOME]), (HOME, 100));
        c.pos.g.pregame.min_inducement_cost = [200_000, 200_000];
        let mut e = entry(DEFAULT);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[PHASE], DONE);
    }
}
