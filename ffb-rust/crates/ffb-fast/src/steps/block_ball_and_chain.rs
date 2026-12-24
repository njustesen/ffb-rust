//! `StepBlockBallAndChain`: `ffb-engine/src/step/mixed/block/step_block_ball_and_chain.rs`.
//!
//! Ported: the step of an attacker who does not move randomly (and of no attacker): the next
//! step. Unported: a Ball and Chain attacker (the pushback of his block starts here, and a
//! failed rush before it ends the turn).
//!
//! Payload: the label and the old defender state (the `PlayerState` id; 0 is "none" and also
//! the id of an unknown state, which the step reads alike). `end_turn` is not in the engine's
//! JSON: it is bit 0 of `Entry::phase`.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_PUSHBACK: usize = 0;
pub const OLD_DEFENDER_STATE: usize = 1;
/// `Entry::phase`: `end_turn`.
pub const PH_END_TURN: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnPushback", GOTO_ON_PUSHBACK),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
];
pub const UNSET: &[&str] = &[];

/// A `PlayerState` id as a payload word (`PState::to_word`: the base and every flag bit in 16
/// bits); `None` for a number that is no state. Read back with [`word_state`].
pub const fn state_word(v: i32) -> Option<i16> {
    crate::pstate::PState::to_word(v)
}

/// The state a [`state_word`] holds.
#[inline]
pub const fn word_state(w: i16) -> crate::pstate::PState {
    crate::pstate::PState::from_word(w)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if ctx.pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::EndTurn => {
            if p.v != 0 {
                e.phase |= PH_END_TURN;
            } else {
                e.phase &= !PH_END_TURN;
            }
        }
        ParamKey::GotoLabelOnPushback => e.p[GOTO_ON_PUSHBACK] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, SkillId, StepId};
    use crate::geom::Path;
    use crate::state::{Position, SkillSet};

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let flow = start(c, &mut Entry::new(StepId::BlockBallAndChain), &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `no_ball_and_chain_goes_next`, `no_acting_player_returns_next`; the Ball and Chain block
    /// is unported.
    #[test]
    fn only_a_ball_and_chain_attacker_is_unported() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        assert_eq!(run(&mut c), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Unported);
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::BlockBallAndChain);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnPushback, v: Label::PUSHBACK as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        let w = state_word(0x101).unwrap();
        assert_eq!(e.p[..2], [Label::PUSHBACK as i16, w]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!((e.phase, e.p[..2] == [Label::PUSHBACK as i16, w]), (PH_END_TURN, true));
        // A selected block target, an eye-gouged and a chomped defender fit the word.
        for v in [0x8101, 0x20101, 0x40101] {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v }), Recv::Pass);
            assert_eq!(word_state(e.p[OLD_DEFENDER_STATE]).0, v as u32);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x80101 }), Recv::Unknown);
    }
}
