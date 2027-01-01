//! `StepPettyCash` (bb2020 + bb2025): `ffb-engine/src/step/mixed/start/step_petty_cash.rs`.
//!
//! Ported whole: the team values' difference goes to the underdog as petty cash
//! (`game_result.*.petty_cash_from_tv_diff`, `Pregame::petty_cash_from_tv_diff`): the home team
//! when its value is lower, the away team when it is higher; nothing with equal values. No die,
//! nothing published. Next step.
//!
//! Not held: `game_result.*.team_value` (no step of the fast core reads it); (F17.2 W2) it is a
//! host-carry record (`Res::TeamValue`). (F17.1) The free petty cash report is a record
//! (`Rep::FreePettyCash`), on recording dice only.
//!
//! Payload: none.

use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` = `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pg = &mut ctx.pos.g.pregame;
    let available = pg.team_value[0].wrapping_sub(pg.team_value[1]);
    let underdog = if available < 0 {
        pg.petty_cash_from_tv_diff[0] = available.unsigned_abs() as i32;
        Some(0u8)
    } else if available > 0 {
        pg.petty_cash_from_tv_diff[1] = available;
        Some(1)
    } else {
        None
    };
    if D::RECORDS {
        // (F17.2 W2) `game_result.*.team_value = max(team_value, tv)` (host carry).
        ctx.dice.report(crate::report::Rep::Res(crate::report::Res::TeamValue { tv: pg.team_value }));
        // `ReportFreePettyCash(underdog, pettyCashFromTvDiff)`, only without
        // INDUCEMENTS_ALWAYS_USE_TREASURY.
        if let Some(t) = underdog.filter(|_| pg.flags & crate::state::pg::ALWAYS_USE_TREASURY == 0) {
            let gold = pg.petty_cash_from_tv_diff[t as usize];
            ctx.dice.report(crate::report::Rep::FreePettyCash { team: t, gold });
        }
    }
    Flow::Next
}

/// `set_parameter`: `false`.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    /// `equal_tv_no_petty_cash`, `away_underdog_gets_petty_cash`, `home_underdog_gets_petty_cash`,
    /// `report_suppressed_when_treasury_always_used_option_enabled` (the value is recorded
    /// whatever the option).
    #[test]
    fn the_underdog_gets_the_difference() {
        for (tv, want) in [
            ([1_000_000, 1_000_000], [0, 0]),
            ([1_200_000, 1_000_000], [0, 200_000]),
            ([800_000, 1_000_000], [200_000, 0]),
        ] {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
            c.pos.g.pregame.team_value = tv;
            let mut e = Entry::new(StepId::PettyCash);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.g.pregame.petty_cash_from_tv_diff, want, "{tv:?}");
            assert_eq!(c.dice.calls, 0);
        }
    }
}
