//! `StepStab` with the bb2025 `StabBehaviour` hook:
//! `ffb-engine/src/step/action/block/step_stab.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/stab_behaviour.rs`.
//!
//! Ported: a block that is not a stab (USING_STAB not true, no acting player, no defender, or no
//! unused skill that stabs): the next step. Unported: the stab (an armour roll and an injury).
//!
//! Payload: the label on success, `using_stab` (unset and false are the same word).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const GOTO_ON_SUCCESS: usize = 0;
pub const USING: usize = 1;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS), Field::flag("usingStab", USING)];
pub const UNSET: &[&str] = &[];

/// `start` (the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if e.p[USING] == 0 || slot == NO_SLOT || pos.g.defender == NO_SLOT {
        return Flow::Next;
    }
    if !pos.players[slot as usize].has_unused_prop(prop::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK) {
        return Flow::Next;
    }
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::UsingStab => e.p[USING] = (p.v != 0) as i16,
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

    fn ctx(stab: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = 3;
        pos.g.defender = 40;
        if stab {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            pos.players[3].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn using() -> Entry {
        let mut e = Entry::new(StepId::Stab);
        set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 1 });
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `not_using_stab_goes_next`, and the hook's guards.
    #[test]
    fn a_block_that_is_no_stab_goes_on() {
        assert_eq!(run(&mut ctx(true), &mut Entry::new(StepId::Stab)), Flow::Next);
        assert_eq!(run(&mut ctx(false), &mut using()), Flow::Next);
        let mut c = ctx(true);
        c.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut c, &mut using()), Flow::Next);
        let mut c = ctx(true);
        c.pos.players[3].used.insert(SkillId::Stab);
        assert_eq!(run(&mut c, &mut using()), Flow::Next);
    }

    /// `using_stab_rolls_armour`: unported.
    #[test]
    fn the_stab_is_unported() {
        assert_eq!(run(&mut ctx(true), &mut using()), Flow::Unported);
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Stab);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::DEFENDER_DROPPED as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 1 }), Recv::Pass);
        assert_eq!(e.p[..2], [Label::DEFENDER_DROPPED as i16, 1]);
        set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 0 });
        assert_eq!(e.p[USING], 0);
    }
}
