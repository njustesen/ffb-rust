//! `StepFoulChainsaw`: `ffb-engine/src/step/mixed/foul/step_foul_chainsaw.rs`.
//!
//! Ported: the step of a fouler without an unused chainsaw, or of a foul that does not use
//! it: the next step.
//!
//! Unported: the chainsaw roll (a fouler with an unused chainsaw who uses it).
//!
//! Payload: the label to go to on a failure and the chainsaw flag.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;
pub const USING_CHAINSAW: usize = 1;

pub const FIELDS: &[Field] = &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE), Field::flag("usingChainsaw", USING_CHAINSAW)];
/// `AbstractStepWithReRoll`'s keys: the step never waits for a re-roll answer here.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !ctx.pos.players[slot as usize].has_unused_prop(prop::BLOCKS_LIKE_CHAINSAW) || e.p[USING_CHAINSAW] == 0 {
        return Flow::Next;
    }
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingChainsaw => e.p[USING_CHAINSAW] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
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

    /// `set_parameter_using_chainsaw_accepted`, `set_parameter_goto_label_accepted`; without a
    /// chainsaw in use the step goes on, and the chainsaw roll is not ported.
    #[test]
    fn only_a_foul_without_the_chainsaw_is_played() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FoulChainsaw);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::APOTHECARY_ATTACKER as i32 }), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::APOTHECARY_ATTACKER as i16);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = 4;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        c.pos.players[4].set_skills(skills);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Pass);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(c.dice.calls, 0);
    }
}
