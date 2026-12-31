//! `StepBlockBallAndChain`: `ffb-engine/src/step/mixed/block/step_block_ball_and_chain.rs`.
//!
//! Ported in full: an attacker who does not move randomly (or none): the next step. A Ball and
//! Chain attacker whose rush failed (END_TURN): the pushback starts (`init_pushback`), he
//! falls, a defender who was prone or stunned is hit on the ground, the pushback label. One
//! whose defender was prone or stunned: the pushback starts, the defender is hit on the
//! ground, the pushback label. Otherwise the next step. (Unported only where `init_pushback`
//! is.)
//!
//! Payload: the label and the old defender state (the `PlayerState` id; 0 is "none" and also
//! the id of an unknown state, which the step reads alike). `end_turn` is not in the engine's
//! JSON: it is bit 0 of `Entry::phase`.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{FALLING, HIT_ON_GROUND};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::block_choice::init_pushback;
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
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
        return Flow::Next;
    }
    let old = e.p[OLD_DEFENDER_STATE];
    let old_down = old != 0 && word_state(old).is_prone_or_stunned();
    let end_turn = e.phase & PH_END_TURN != 0;
    if !end_turn && !old_down {
        return Flow::Next;
    }
    init_pushback(pos, &mut ctx.dice, fx);
    if end_turn {
        // The attacker falls (his rush failed).
        if let Some(st) = pos.board.state(slot) {
            pos.board.set_state(slot, st.change_base(FALLING));
        }
    }
    if old_down && pos.g.defender != NO_SLOT {
        pos.board.set_state(pos.g.defender, word_state(old).change_base(HIT_ON_GROUND));
    }
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_PUSHBACK] as u8))
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => {
                // (m37 r8, class a) OLD_DEFENDER_STATE is published by the fast core only, a
                // held state.
                debug_assert!(false, "BlockBallAndChain: an old defender state that is not held");
                return Recv::Unknown;
            }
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

    /// `without_moves_randomly_returns_next`, `no_acting_player_returns_next`; a Ball and Chain
    /// attacker without a failed rush and with a standing defender: the next step too.
    #[test]
    fn only_a_ball_and_chain_attacker_starts_the_pushback() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        assert_eq!(run(&mut c), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// The attacker on (5, 5) with Ball and Chain blocking the defender (slot 30) on (6, 5).
    fn block(defender_state: u32) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, crate::geom::Coord::new(5, 5));
        c.pos.board.set_state(3, crate::pstate::PState(crate::pstate::MOVING));
        c.pos.board.set_coord(30, crate::geom::Coord::new(6, 5));
        c.pos.board.set_state(30, crate::pstate::PState(defender_state));
        c.pos.g.defender = 30;
        c
    }

    fn entry(old: u32, end_turn: bool) -> Entry {
        let mut e = Entry::new(StepId::BlockBallAndChain);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnPushback, v: Label::PUSHBACK as i32 });
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: old as i32 });
        set_param(&mut e, &Param { key: ParamKey::EndTurn, v: end_turn as i32 });
        e
    }

    /// Java `executeStep`, the END_TURN branch: the pushback starts, the attacker falls, a
    /// prone defender is hit on the ground.
    #[test]
    fn a_failed_rush_falls_and_starts_the_pushback() {
        use crate::pstate::{PState, PRONE, STANDING};
        let mut c = block(STANDING);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(STANDING, true), &mut fx), Flow::Goto(Label::PUSHBACK));
        assert_eq!(c.pos.board.state(3).unwrap().base(), FALLING);
        assert_eq!(c.pos.board.state(30), Some(PState(STANDING)));
        assert!(fx.published(0).is_some());
        let mut c = block(PRONE);
        start(&mut c, &mut entry(PRONE, true), &mut Box::new(Fx::new()));
        assert_eq!(c.pos.board.state(30).unwrap().base(), HIT_ON_GROUND);
    }

    /// The prone-or-stunned branch: the pushback starts, the defender is hit on the ground,
    /// the attacker stands.
    #[test]
    fn a_prone_defender_is_hit_on_the_ground() {
        use crate::pstate::{MOVING, STUNNED};
        let mut c = block(STUNNED);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(STUNNED, false), &mut fx), Flow::Goto(Label::PUSHBACK));
        assert_eq!(c.pos.board.state(30).unwrap().base(), HIT_ON_GROUND);
        assert_eq!(c.pos.board.state(3).unwrap().base(), MOVING);
    }

    /// `set_parameter_end_turn`, `set_parameter_old_defender_state`,
    /// `set_parameter_goto_label_on_pushback`.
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
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x80101 }));
    }
}
