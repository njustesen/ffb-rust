//! bb2025 `StepChomp`: `ffb-engine/src/step/bb2025/block/step_chomp.rs`.
//!
//! Ported: a block that is no chomp (no acting player, no skill that pins players, or
//! USING_CHOMP false): the next step. Unported: everything with the skill and USING_CHOMP (the
//! engine still goes on for a player who is standing up outside a blitz; that test is not
//! ported, so that case is unported too).
//!
//! Payload: `using_chomp` and the label. The re-roll fields are only set on the unported path.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const USING: usize = 0;
pub const GOTO_ON_END: usize = 1;

pub const FIELDS: &[Field] = &[Field::flag("usingChomp", USING), Field::label("gotoLabelOnEnd", GOTO_ON_END)];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || e.p[USING] == 0 {
        return Flow::Next;
    }
    if !ctx.pos.players[slot as usize].has_prop(prop::CAN_PIN_PLAYERS) {
        return Flow::Next;
    }
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingChomp => e.p[USING] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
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

    fn ctx(mouth: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = 3;
        pos.g.defender = 40;
        if mouth {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::MonstrousMouth);
            pos.players[3].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::Chomp);
        for (key, v) in [(ParamKey::UsingChomp, using as i32), (ParamKey::GotoLabelOnEnd, Label::END_BLOCKING as i32)] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `not_using_chomp_goes_next`, `no_skill_goes_next`; the chomp is unported.
    #[test]
    fn only_a_chomp_is_unported() {
        assert_eq!(run(&mut ctx(false), &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut step(false)), Flow::Next);
        let mut c = ctx(true);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        assert_eq!(ctx(true).pos.players[3].has_prop(prop::CAN_PIN_PLAYERS), run(&mut ctx(true), &mut step(true)) == Flow::Unported);
        assert_eq!(step(true).p[..2], [1, Label::END_BLOCKING as i16]);
    }
}
