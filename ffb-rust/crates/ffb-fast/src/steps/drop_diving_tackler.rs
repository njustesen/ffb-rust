//! `StepDropDivingTackler`: `ffb-engine/src/step/mixed/move_/step_drop_diving_tackler.rs`.
//!
//! Ported: Diving Tackle was not used, or there is no defender: the defender is published as
//! PLAYER_ID and cleared.
//!
//! Unported: Diving Tackle was used and there is a defender (the tackler is moved and dropped).
//!
//! Payload: using diving tackle, the square left (`Coord::pack`, 0 = none).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const USING_DIVING_TACKLE: usize = 0;
pub const FROM: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0),
];
pub const UNSET: &[&str] = &[];

/// `start` / `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let defender = pos.g.defender;
    if e.p[USING_DIVING_TACKLE] != 0 && defender != NO_SLOT {
        return Flow::Unported;
    }
    // The engine publishes the id, or the empty id for no defender.
    fx.publish(ParamKey::PlayerId, if defender == NO_SLOT { NO_PLAYER as i32 } else { defender as i32 });
    pos.g.defender = NO_SLOT;
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingDivingTackle => e.p[USING_DIVING_TACKLE] = (p.v != 0) as i16,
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

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn without_diving_tackle_clears_defender() {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        c.pos.g.defender = 40;
        assert_eq!(run(&mut c, &mut Entry::new(StepId::DropDivingTackler)), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn a_used_diving_tackle_needs_a_defender_to_be_unported() {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        let mut e = Entry::new(StepId::DropDivingTackler);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 }), Recv::Pass);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.g.defender = 40;
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
        assert_eq!(c.pos.g.defender, 40);
    }
}
