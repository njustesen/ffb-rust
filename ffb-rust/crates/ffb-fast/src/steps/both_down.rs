//! `StepBothDown`: `ffb-engine/src/step/mixed/block/step_both_down.rs`.
//!
//! Ported whole. The defender is FALLING unless he prevents the fall on Both Down (Block) and
//! has tackle zones; then he gets his old state back. The attacker is FALLING unless he
//! prevents the fall.
//!
//! A defender who keeps his feet while no old state is held is impossible by construction
//! (m37: InitBlocking and the multiple block publish it on every path here): a debug
//! assertion, and his state is left, as the engine does.
//!
//! Payload: the old defender state (`PlayerState` id). Nothing is consumed.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::FALLING;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::{state_word, word_state};
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;

pub const FIELDS: &[Field] = &[Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let defender = pos.g.defender;
    if defender != NO_SLOT {
        let prevents = pos.players[defender as usize].has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN);
        let state = pos.board.state(defender);
        if !(prevents && state.is_some_and(|s| s.has_tacklezones())) {
            if let Some(state) = state {
                pos.board.set_state(defender, state.change_base(FALLING));
            }
        } else {
            // (Class a, m37) Every path here published the old defender state (InitBlocking,
            // the multiple block); without one the engine leaves his state.
            debug_assert!(e.p[OLD_DEFENDER_STATE] != 0, "BothDown without an old defender state");
            if e.p[OLD_DEFENDER_STATE] != 0 {
                pos.board.set_state(defender, word_state(e.p[OLD_DEFENDER_STATE]));
            }
        }
    }
    let attacker = pos.acting.slot;
    if attacker != NO_SLOT && !pos.players[attacker as usize].has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN) {
        if let Some(state) = pos.board.state(attacker) {
            pos.board.set_state(attacker, state.change_base(FALLING));
        }
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::OldDefenderState {
        match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        }
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BLOCKED, MOVING, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: Slot = 1;
    const DEF: Slot = 40;
    const OLD: u32 = STANDING | BIT_ACTIVE;

    fn game(attacker_block: bool, defender_block: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 6));
        pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Block);
        if attacker_block {
            pos.players[ATT as usize].set_skills(skills);
        }
        if defender_block {
            pos.players[DEF as usize].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> (u32, u32) {
        let mut e = Entry::new(StepId::BothDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: OLD as i32 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        (c.pos.board.state(ATT).unwrap().0, c.pos.board.state(DEF).unwrap().0)
    }

    /// `both_fall_without_block_skill`, `attacker_block_skill_prevents_attacker_fall`,
    /// `defender_block_skill_with_tacklezones_prevents_fall`.
    #[test]
    fn block_keeps_a_player_on_his_feet() {
        assert_eq!(run(&mut game(false, false)), (FALLING | BIT_ACTIVE, FALLING | BIT_ACTIVE));
        assert_eq!(run(&mut game(true, false)), (MOVING | BIT_ACTIVE, FALLING | BIT_ACTIVE));
        assert_eq!(run(&mut game(false, true)), (FALLING | BIT_ACTIVE, OLD));
        assert_eq!(run(&mut game(true, true)), (MOVING | BIT_ACTIVE, OLD));
    }

    /// `defender_block_skill_without_tacklezones_still_falls`.
    #[test]
    fn a_defender_without_tackle_zones_falls_with_block() {
        let mut c = game(false, true);
        c.pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE | BIT_CONFUSED));
        assert_eq!(run(&mut c), (FALLING | BIT_ACTIVE, FALLING | BIT_ACTIVE | BIT_CONFUSED));
    }

    /// (m37, class a) No old state with Block: a debug assertion (every path publishes one).
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "BothDown without an old defender state")]
    fn no_old_state_with_block_is_a_debug_assertion() {
        let mut c = game(false, true);
        let mut e = Entry::new(StepId::BothDown);
        let _ = start(&mut c, &mut e, &mut Box::new(Fx::new()));
    }

    #[test]
    fn a_number_that_is_no_state_is_unknown() {
        let mut e = Entry::new(StepId::BothDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x80101 }), Recv::Unknown);
    }

    /// An eye-gouged defender with Block gets the whole old state back.
    #[test]
    fn a_state_with_a_high_flag_is_restored() {
        let old = OLD | crate::pstate::BIT_EYE_GOUGED | crate::pstate::BIT_CHOMPED;
        let mut c = game(false, true);
        c.pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE | crate::pstate::BIT_EYE_GOUGED | crate::pstate::BIT_CHOMPED));
        let mut e = Entry::new(StepId::BothDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: old as i32 }), Recv::Pass);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(old)));
    }
}
