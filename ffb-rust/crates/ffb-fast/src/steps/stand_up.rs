//! bb2025 `StepStandUp`: `ffb-engine/src/step/bb2025/move_/step_stand_up.rs`.
//!
//! Ported: the pass-through (the acting player is not standing up, or has moved) and the free
//! stand-up (MA 3 or more, or a skill that stands up for free): the player is shown MOVING and
//! has moved; `standingUp` stays set, as in the engine.
//!
//! Unported: the rolled stand-up (MA below 3 without such a skill, or no acting player), at the
//! branch that decides it: it commits the target selection (not carried), and a failed roll
//! offers a re-roll. The re-roll continuation (`reRolledAction == STAND_UP`) is never entered:
//! the re-roll fields are `UNSET`.
//!
//! Payload: the label to go to on failure. The engine step's kept roll is not serialized and
//! only lives across the re-roll offer.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::MOVING;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, stat, td};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;

/// Java `Constant.MINIMUM_MOVE_TO_STAND_UP`.
const MINIMUM_MOVE_TO_STAND_UP: i8 = 3;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE)];
/// `AbstractStepWithReRoll`'s keys.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step` with no re-rolled action).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    if !pos.acting.flag(ap::STANDING_UP) || pos.acting.flag(ap::HAS_MOVED) {
        return Flow::Next;
    }
    pos.g.concession_possible = false;
    let slot = pos.acting.slot;
    // Without an acting player the engine rolls.
    let roll_stand_up = slot == NO_SLOT || {
        let p = &pos.players[slot as usize];
        p.stats[stat::MA] < MINIMUM_MOVE_TO_STAND_UP && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE)
    };
    if roll_stand_up {
        return Flow::Unported;
    }
    if let Some(ps) = pos.board.state(slot) {
        pos.board.set_state(slot, ps.change_base(MOVING));
    }
    pos.acting.set_flag(ap::HAS_MOVED, true);
    Flow::Next
}

/// `set_parameter`: the failure label. Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, PRONE};
    use crate::state::{Position, SkillSet};

    const P1: u8 = 3;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// A prone acting player of the given MA, standing up.
    fn standing_up(ma: i8) -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.board.set_coord(P1, Coord::new(5, 5));
        c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE | BIT_ROOTED));
        c.pos.players[P1 as usize].stats[stat::MA] = ma;
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut e = Entry::new(StepId::StandUp).with(GOTO_ON_FAILURE, Label::END_SELECTING as i16);
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// `not_standing_up_returns_next_step_immediately`: only the turn is marked started.
    #[test]
    fn a_player_that_is_not_standing_up_goes_on() {
        let mut c = standing_up(6);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        c.pos.g.concession_possible = true;
        let acting = c.pos.acting;
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.acting, acting);
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ACTIVE | BIT_ROOTED)));
        assert!(c.pos.g.concession_possible);
        assert!(c.pos.turn[0].flag(td::TURN_STARTED) && !c.pos.turn[1].flag(td::TURN_STARTED));
        assert_eq!(c.dice.calls, 0);
    }

    /// `already_moved_returns_next_step_immediately`, here for the away team's turn.
    #[test]
    fn a_player_that_has_moved_goes_on() {
        let mut c = standing_up(6);
        c.pos.g.home_playing = false;
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.g.concession_possible = true;
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P1).unwrap().base(), PRONE);
        assert!(c.pos.g.concession_possible);
        assert!(c.pos.turn[1].flag(td::TURN_STARTED) && !c.pos.turn[0].flag(td::TURN_STARTED));
    }

    /// `rolled_success_clears_standing_up_but_free_stand_up_does_not` (the free half) and
    /// `a_stood_up_player_stays_moving_for_the_rest_of_the_activation`: MOVING with the flags
    /// kept, has moved, still standing up, no die.
    #[test]
    fn a_free_stand_up_leaves_the_player_moving_and_standing_up() {
        for ma in [3, 6] {
            let mut c = standing_up(ma);
            c.pos.g.concession_possible = true;
            assert_eq!(run(&mut c), Flow::Next);
            assert_eq!(c.pos.board.state(P1), Some(PState(MOVING | BIT_ACTIVE | BIT_ROOTED)));
            assert!(c.pos.acting.flag(ap::HAS_MOVED) && c.pos.acting.flag(ap::STANDING_UP));
            assert!(!c.pos.g.concession_possible);
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// A skill that stands up for free needs no roll at MA 2.
    #[test]
    fn a_free_stand_up_skill_needs_no_roll() {
        let free = SkillId::ALL.iter().copied().find(|s| crate::props::skill_props(*s).has(prop::CAN_STAND_UP_FOR_FREE));
        let free = free.expect("a skill with canStandUpForFree");
        let mut c = standing_up(2);
        let mut skills = SkillSet::EMPTY;
        skills.insert(free);
        c.pos.players[P1 as usize].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P1).unwrap().base(), MOVING);
        assert!(c.pos.acting.flag(ap::HAS_MOVED));
    }

    /// The rolled stand-up (the engine tests with `movement = 2`) is not ported: no die is
    /// drawn here.
    #[test]
    fn a_rolled_stand_up_is_unported() {
        let mut c = standing_up(2);
        assert_eq!(run(&mut c), Flow::Unported);
        assert_eq!(c.dice.calls, 0);
        // No acting player: the engine rolls.
        let mut c = ctx();
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        assert_eq!(run(&mut c), Flow::Unported);
    }

    /// `set_parameter_goto_label_on_failure_accepted`; other keys change nothing.
    #[test]
    fn the_failure_label_is_stored() {
        let mut e = Entry::new(StepId::StandUp);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_SELECTING as i16);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
