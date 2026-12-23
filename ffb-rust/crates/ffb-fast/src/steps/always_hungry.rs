//! bb2025 `StepAlwaysHungry`: `ffb-engine/src/step/bb2025/ttm/step_always_hungry.rs`.
//!
//! Ported: the step of a thrower without a skill that might eat the player to throw (and
//! without a thrown player or an acting player): the next step.
//!
//! Unported: a thrower with such a skill (the Always Hungry roll, its re-roll and the escape
//! roll).
//!
//! Payload: the two labels, the thrown player (slot + 1, 0 = none), `is_kicked`.

use crate::board::{NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
pub const GOTO_ON_SUCCESS: usize = 1;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 2;
pub const KICKED: usize = 3;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::flag("isKickedPlayer", KICKED),
];
/// `AbstractStepWithReRoll`'s keys: set only while the roll's re-roll is offered.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 {
        return Flow::Next;
    }
    let thrower = ctx.pos.acting.slot;
    if thrower == NO_SLOT {
        return Flow::Next;
    }
    // Neither the roll (the skill unused) nor the escape (the skill used) without the skill.
    if ctx.pos.players[thrower as usize].has_prop(prop::MIGHT_EAT_PLAYER_TO_THROW) {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::ThrownPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            }
        }
        ParamKey::IsKickedPlayer => e.p[KICKED] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::Path;
    use crate::state::{Position, SkillSet};

    /// `no_thrown_player_returns_next`, `no_always_hungry_skill_returns_next`: no die; a
    /// thrower with the skill is unported.
    #[test]
    fn a_thrower_who_is_not_always_hungry_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::AlwaysHungry);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: 2 }), Recv::Pass);
        assert_eq!(e.p[THROWN], 3);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = 1;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::AlwaysHungry);
        c.pos.players[1].set_skills(skills);
        assert!(c.pos.players[1].has_prop(prop::MIGHT_EAT_PLAYER_TO_THROW));
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(c.dice.calls, 0);
    }
}
