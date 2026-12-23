//! bb2025 `StepFallDown`: `ffb-engine/src/step/bb2025/move_/step_fall_down.rs`.
//!
//! Ported: no acting player, so nothing falls.
//!
//! Unported: every fall (the injury roll and the drop player context are not carried).
//!
//! Payload: the square left (`Coord::pack`, 0 = none). Not held: the injury type; the
//! parameter that sets it answers `Recv::Unknown`.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const FROM: usize = 0;

pub const FIELDS: &[Field] = &[Field::new("coordinateFrom", FROM, FieldKind::Coord, 0)];
pub const UNSET: &[&str] = &["injuryType"];

/// `start` / `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    if ctx.pos.acting.slot == NO_SLOT {
        return Flow::Next;
    }
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::InjuryTypeName => return Recv::Unknown,
        ParamKey::CoordinateFrom => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[FROM] = 0;
            } else if c.pack() == 0 {
                // Square (0, 0) packs to the word for "none".
                return Recv::Unknown;
            } else {
                e.p[FROM] = c.pack();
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
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    #[test]
    fn no_acting_player_is_next_and_a_fall_is_unported() {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FallDown);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = 3;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn set_parameter_coordinate_from_accepted() {
        let mut e = Entry::new(StepId::FallDown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[FROM], Coord::new(5, 5).pack());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryTypeName, v: 0 }), Recv::Unknown);
    }
}
