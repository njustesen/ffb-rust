//! `StepSpectators` (bb2020 + bb2025): `ffb-engine/src/step/mixed/start/step_spectators.rs`.
//!
//! Ported whole: one d3 on the main stream for the home team, then one for the away team;
//! each team's fan factor (`game_result.*.fan_factor`, `Scalars::fan_factor`) is its dedicated
//! fans plus its roll. Next step.
//!
//! Not carried: the database update. (F17.1) The two fan-factor reports are records
//! (`Rep::FanFactor`), on recording dice only.
//!
//! Payload: the dedicated fans of the home and of the away team (`team.dedicated_fans`, which
//! the position does not hold), given by the sequence (`init_start_game::sequence`). The engine
//! step has no JSON fields; the step never waits, so no decision shows it.

use crate::dice::{Dice, RollKind};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const DEDICATED_HOME: usize = 0;
pub const DEDICATED_AWAY: usize = 1;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start`: `roll_spectators`, then the next step.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let home = ctx.dice.d3(RollKind::Other);
    let fan_home = e.p[DEDICATED_HOME] as i32 + home;
    let away = ctx.dice.d3(RollKind::Other);
    let fan_away = e.p[DEDICATED_AWAY] as i32 + away;
    if fan_home > i8::MAX as i32 || fan_away > i8::MAX as i32 || fan_home < 0 || fan_away < 0 {
        return Flow::Unported;
    }
    ctx.pos.g.fan_factor = [fan_home as _, fan_away as _];
    if D::RECORDS {
        // `ReportFanFactor(roll, dedicatedFans, teamId)`, home then away (after both rolls).
        ctx.dice.report(crate::report::Rep::FanFactor { team: 0, roll: home as i8, dedicated: e.p[DEDICATED_HOME] });
        ctx.dice.report(crate::report::Rep::FanFactor { team: 1, roll: away as i8, dedicated: e.p[DEDICATED_AWAY] });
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
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    struct Rolls([i32; 2], u64);
    impl Dice for Rolls {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 3);
            self.1 += 1;
            self.0[self.1 as usize - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    /// `fan_factor_is_dedicated_fans_plus_one_d3_each`,
    /// `consumes_exactly_one_d3_per_team_two_draws_total`, `fan_factor_bounds_for_zero_dedicated_fans`:
    /// home first, then away, one d3 each.
    #[test]
    fn each_team_rolls_one_d3_on_its_dedicated_fans() {
        for (fans, rolls, want) in [([5, 4], [1, 3], [6, 7]), ([0, 0], [3, 2], [3, 2])] {
            let mut c = Ctx { pos: Position::blank(), dice: Rolls(rolls, 0), path: Path::EMPTY };
            let mut e = Entry::new(StepId::Spectators).with(DEDICATED_HOME, fans[0]).with(DEDICATED_AWAY, fans[1]);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.dice.main_calls(), 2);
            assert_eq!([c.pos.g.fan_factor[0] as i32, c.pos.g.fan_factor[1] as i32], want);
        }
    }
}
