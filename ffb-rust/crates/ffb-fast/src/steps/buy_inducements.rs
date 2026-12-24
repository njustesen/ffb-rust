//! bb2025 `StepBuyInducements`: `ffb-engine/src/step/bb2025/start/step_buy_inducements.rs`.
//!
//! Ported: the answer that buys nothing and hires nobody (`act::BUY_NOTHING`) at a dialog of
//! the HOME or AWAY phase: `execute_step` swaps to the team not asked yet (its gold, then its
//! dialog when it can afford the cheapest inducement) or leaves the step: the opening kick-off,
//! the two AFTER_INDUCEMENTS_PURCHASED windows (the team with the higher new team value
//! first), RIOTOUS_ROOKIES and PRAYERS are pushed, Bribery and Corruption is granted, and
//! TV_HOME, TV_AWAY, PRAYERS_BOUGHT_HOME and PRAYERS_BOUGHT_AWAY are published.
//!
//! The step holds the used gold and the prayers bought of both teams outside its JSON. With
//! nothing bought they stay 0, which is what they are at the first dialog; the bridge enters a
//! waiting step only there (`enter` refuses one whose two gold fields are both set) and only
//! with empty inducement sets, so the sets the leave works on hold nothing but what it grants.
//!
//! Unported: a purchase (any other command); `start` (`init`: the step is built by the start
//! of the game, before the first decision); a phase other than HOME or AWAY at a command; gold
//! that is no whole thousand or does not fit the payload word.
//!
//! Not carried: the dialogs, the reports, the treasury and petty-cash bookkeeping of the game
//! result (`set_under_dog_cash_values`: not held, no rule of the game reads it).
//!
//! Payload: the phase (index of [`PHASE_NAMES`]), the available gold of the home and of the
//! away team in thousands (`PH_GOLD_HOME` / `PH_GOLD_AWAY` say a value is set), the parallel
//! flag.

use crate::dice::Dice;
use crate::enums::{ParamKey, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, pg, Position};
use crate::steps::{init_inducement, Field, FieldKind};

pub const PHASE: usize = 0;
pub const GOLD_HOME: usize = 1;
pub const GOLD_AWAY: usize = 2;
pub const PARALLEL: usize = 3;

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
    Field::flag("inducementsSelectedParallel", PARALLEL),
];
/// The buffered commands of the parallel mode (none in this translation, which never fills
/// the list).
pub const UNSET: &[&str] = &["inducementCommands"];

/// `start`: `execute_step` in INIT (`init`), which runs before the first decision of a game.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Unported
}

/// `handle_command`: CLIENT_BUY_INDUCEMENTS with nothing bought (`apply_purchase` changes
/// nothing: the set gains no inducement, the used gold stays 0, no prayers), then
/// `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::BUY_NOTHING {
        return Flow::Unported;
    }
    // `execute_step`: HOME / AWAY → `swap_team`.
    if e.p[PHASE] != HOME && e.p[PHASE] != AWAY {
        return Flow::Unported;
    }
    if !swap_team(&ctx.pos, e) {
        return Flow::Unported;
    }
    if e.p[PHASE] == DONE {
        return leave_step(&mut ctx.pos, e, fx);
    }
    // The other team's dialog.
    Flow::Continue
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
    let unlimited = e.p[PARALLEL] != 0 || pg.flags & pg::ALWAYS_USE_TREASURY != 0;
    let available = available_gold(pos, to_home, unlimited, 0);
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

/// `leave_step` with nothing bought by either team.
fn leave_step(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let new_tv_home = pos.g.pregame.team_value[0];
    let new_tv_away = pos.g.pregame.team_value[1];
    // The opening kick-off (`opening_kickoff_sequence_for`, `apply_ask_for_kick_after_roll`,
    // `apply_dwarfen_wisdom`).
    crate::seqs::kickoff(fx, true, pos.g.options & opt::ASK_FOR_KICK_AFTER_ROLL != 0);
    let first_home = new_tv_home > new_tv_away;
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, first_home, false);
    init_inducement::inducement(fx, init_inducement::phase::AFTER_INDUCEMENTS_PURCHASED, !first_home, false);
    fx.push(&[Entry::new(StepId::RiotousRookies)]);
    fx.push(&[Entry::new(StepId::Prayers)]);
    // `grant_special_rule_inducements`: Bribery and Corruption, one use ("briberyAndCorruption",
    // value 1, REROLL_ARGUE; the sets held nothing). No inducement with usage BUGMAN was bought.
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

    /// A purchase, any other command, and a step that is not at a dialog are not played; gold
    /// that is no whole thousand is not held.
    #[test]
    fn what_is_not_played() {
        let mut c = ctx();
        let mut e = waiting(HOME, Some(0), None);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        let mut e = waiting(INIT, None, None);
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut Fx::new()), Flow::Unported);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Unported);
        c.pos.g.pregame.treasury = [0, 12_345];
        c.pos.g.pregame.flags |= pg::ALWAYS_USE_TREASURY;
        let mut e = waiting(HOME, Some(0), None);
        let before = e;
        assert_eq!(command(&mut c, &mut e, &nothing(), &mut Fx::new()), Flow::Unported);
        assert_eq!(e, before);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::TvHome, v: 1 }), Recv::Pass);
    }
}
