//! bb2025 `StepBlockChainsaw`: `ffb-engine/src/step/bb2025/block/step_block_chainsaw.rs`.
//!
//! Ported: a block that is no chainsaw attack (no acting player, no skill that blocks like a
//! chainsaw, or USING_CHAINSAW false): the next step. Unported: the chainsaw roll.
//!
//! Payload: the two labels and `using_chainsaw`. The re-roll fields are only set on the
//! unported path.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const GOTO_ON_SUCCESS: usize = 0;
pub const GOTO_ON_FAILURE: usize = 1;
pub const USING: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("usingChainsaw", USING),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !ctx.pos.players[slot as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW) || e.p[USING] == 0 {
        return Flow::Next;
    }
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::UsingChainsaw => e.p[USING] = (p.v != 0) as i16,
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

    fn ctx(chainsaw: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = 3;
        pos.g.defender = 40;
        if chainsaw {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Chainsaw);
            pos.players[3].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::BlockChainsaw);
        for (key, v) in [
            (ParamKey::GotoLabelOnSuccess, Label::DEFENDER_DROPPED as i32),
            (ParamKey::GotoLabelOnFailure, Label::ATTACKER_DROPPED as i32),
            (ParamKey::UsingChainsaw, using as i32),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `no_chainsaw_skill_goes_next`, `not_using_chainsaw_goes_next`,
    /// `no_acting_player_returns_next`; the roll is unported.
    #[test]
    fn only_a_chainsaw_attack_is_unported() {
        assert_eq!(run(&mut ctx(false), &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut step(false)), Flow::Next);
        let mut c = ctx(true);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut step(true)), Flow::Unported);
        assert_eq!(step(true).p[..3], [Label::DEFENDER_DROPPED as i16, Label::ATTACKER_DROPPED as i16, 1]);
    }
}
