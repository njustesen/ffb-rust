//! bb2025 `StepJump`: `ffb-engine/src/step/bb2025/move_/step_jump.rs`, the flow of the newest
//! revision (`execute_step_1121`).
//!
//! Ported: the acting player is not jumping, so the step does nothing.
//!
//! Unported: every jump (whether it may still jump, the roll, Diving Tackle, the fall).
//!
//! Payload: the failure label, the move start (`steps::sq_word`, 0 = none), the roll (never set
//! here). Not held: using diving tackle and the flags of a jump under way.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const MOVE_START: usize = 1;
pub const ROLL: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::square("moveStart", MOVE_START),
    Field::new("roll", ROLL, FieldKind::Int, 0),
];
/// The keys of both JSON forms of the engine step (before and after its first run).
pub const UNSET: &[&str] = &[
    "reRolledAction",
    "reRollSource",
    "playerIdSingleUseReRoll",
    "usingDivingTackle",
    "alreadyReported",
    "usingModifierIgnoringSkillBeforeRoll",
    "usingModifierIgnoringSkill",
    "dtRerollAsked",
    "status",
    "modifierChoiceOffered",
    "freeModifiersOptional",
    "selectedAgilityModifierSkills",
    "declinedAgilityModifierSkills",
    "pendingAgilityModifierSkill",
];

/// `start` / `execute_step_1121`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    if ctx.pos.acting.flag(ap::JUMPING) {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::MoveStart => e.p[MOVE_START] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        // `Some(v)`: the payload has no word for it.
        ParamKey::UsingDivingTackle => {
            if p.v != 0 {
                return Recv::Unknown;
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::state::Position;

    #[test]
    fn not_jumping_is_next_and_a_jump_is_unported() {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::Jump);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        c.pos.acting.set_flag(ap::JUMPING, true);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
    }

    #[test]
    fn set_parameter_move_start_and_failure_label_accepted() {
        let mut e = Entry::new(StepId::Jump);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::GotoLabelOnFailure, Label::STEADY_FOOTING as i32), Recv::Pass);
        assert_eq!(give(ParamKey::MoveStart, Coord::new(5, 5).pack() as i32), Recv::Pass);
        assert_eq!(give(ParamKey::UsingDivingTackle, 0), Recv::Pass);
        assert_eq!(give(ParamKey::UsingDivingTackle, 1), Recv::Unknown);
        assert_eq!(e.p[..3], [Label::STEADY_FOOTING as i16, Coord::new(5, 5).pack() + 1, 0]);
        // Square (0, 0) is held too; none is 0.
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: 0 }), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
    }
}
