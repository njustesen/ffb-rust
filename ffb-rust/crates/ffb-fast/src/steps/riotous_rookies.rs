//! `StepRiotousRookies`: `ffb-engine/src/step/phase/inducement/step_riotous_rookies.rs`.
//!
//! Ported: no team has an inducement with usage ADD_LINEMEN (`pg::ADD_LINEMEN_*`) → NEXT_STEP.
//! Unported: a team that has one (the rookies' dice and the players added to the team).
//!
//! Payload: none.

use crate::dice::Dice;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::pg;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start`: `hire_riotous_rookies` for the home team, then the away team.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    if ctx.pos.g.pregame.flags & (pg::ADD_LINEMEN_HOME | pg::ADD_LINEMEN_AWAY) != 0 {
        return Flow::Unported;
    }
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
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    /// `start_returns_next_step`; a team with riotous rookies is not played.
    #[test]
    fn without_riotous_rookies_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::RiotousRookies);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        for bit in [pg::ADD_LINEMEN_HOME, pg::ADD_LINEMEN_AWAY] {
            c.pos.g.pregame.flags = bit;
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Unported);
        }
    }
}
