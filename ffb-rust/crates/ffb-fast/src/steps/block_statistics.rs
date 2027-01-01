//! `StepBlockStatistics`: `ffb-engine/src/step/action/block/step_block_statistics.rs`.
//!
//! Ported whole: the first block of an activation marks the acting player as having blocked,
//! the turn as started and a concession as no longer possible. The block count of the game
//! result is a statistic no rule reads and is not held.
//!
//! Payload: the increment of that count, stored as increment - 1 (the engine's default is 1).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, td};
use crate::steps::{Field, FieldKind};

/// `increment - 1`.
pub const INCREMENT: usize = 0;

pub const FIELDS: &[Field] = &[Field::new("number", INCREMENT, FieldKind::Int, 0).biased(-1)];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if pos.acting.slot == NO_SLOT {
        return Flow::Next;
    }
    if !pos.acting.flag(ap::HAS_BLOCKED) {
        pos.acting.set_flag(ap::HAS_BLOCKED, true);
        pos.active_turn().set_flag(td::TURN_STARTED, true);
        pos.g.concession_possible = false;
        // (F17.2 W2) `playerResult.blocks += increment`, for the host carry.
        if D::RECORDS {
            use crate::report::{stat, Rep, Res};
            ctx.dice.report(Rep::Res(Res::Add { slot: pos.acting.slot, stat: stat::BLOCKS, n: e.p[INCREMENT] + 1 }));
        }
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PlayerIdToRemove => e.p[INCREMENT] -= 1,
        ParamKey::Increment => match i16::try_from(p.v - 1) {
            Ok(v) => e.p[INCREMENT] = v,
            Err(_) => return Recv::Unknown,
        },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.concession_possible = true;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        start(c, &mut Entry::new(StepId::BlockStatistics), &mut Box::new(Fx::new()))
    }

    /// `first_block_sets_has_blocked_and_turn_started`.
    #[test]
    fn the_first_block_marks_the_player_and_the_turn() {
        let mut c = ctx();
        c.pos.acting.slot = 3;
        assert_eq!(run(&mut c), Flow::Next);
        assert!(c.pos.acting.flag(ap::HAS_BLOCKED));
        assert!(c.pos.turn[0].flag(td::TURN_STARTED));
        assert!(!c.pos.turn[1].flag(td::TURN_STARTED));
        assert!(!c.pos.g.concession_possible);
        assert_eq!(c.dice.calls, 0);
    }

    /// `already_blocked_does_not_change_state`, `no_acting_player_returns_next`.
    #[test]
    fn a_second_block_or_no_player_changes_nothing() {
        let mut c = ctx();
        c.pos.acting.slot = 3;
        c.pos.acting.set_flag(ap::HAS_BLOCKED, true);
        let before = (c.pos.acting, c.pos.turn, c.pos.g.concession_possible);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!((c.pos.acting, c.pos.turn, c.pos.g.concession_possible), before);
        let mut c = ctx();
        let before = (c.pos.acting, c.pos.turn, c.pos.g.concession_possible);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!((c.pos.acting, c.pos.turn, c.pos.g.concession_possible), before);
    }

    /// `set_parameter`: INCREMENT sets the count, PLAYER_ID_TO_REMOVE lowers it by one.
    #[test]
    fn the_increment_is_held_minus_one() {
        let mut e = Entry::new(StepId::BlockStatistics);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerIdToRemove, v: 3 }), Recv::Pass);
        assert_eq!(e.p[INCREMENT], -1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::Increment, v: 2 }), Recv::Pass);
        assert_eq!(e.p[INCREMENT], 1);
        assert_eq!(FIELDS[0].bias, -1);
    }
}
