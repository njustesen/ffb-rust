//! `StepMoveBallAndChain` (mixed, bb2020 + bb2025):
//! `ffb-engine/src/step/mixed/move_/step_move_ball_and_chain.rs`.
//!
//! Ported: a player that does not move randomly, and a Ball and Chain player whose step holds
//! no COORDINATE_FROM or no COORDINATE_TO: the next step. The scatter of a Ball and Chain
//! player is unported.
//!
//! Payload: the two labels, COORDINATE_FROM, COORDINATE_TO, the original COORDINATE_TO. `phase`
//! bit 0 / bit 1: COORDINATE_FROM / COORDINATE_TO was written by a parameter. A new entry's
//! payload is all zero and zero is "no coordinate" (the engine step's default); square (0, 0),
//! whose packed word is zero too, is told apart by the bit. A stack loaded through `FIELDS`
//! has no bit: there square (0, 0) reads as "none". The scatter direction, the re-roll setting
//! and the re-roll fields are not held.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NONE};

pub const GOTO_ON_END: usize = 0;
pub const GOTO_ON_FALL_DOWN: usize = 1;
pub const COORDINATE_FROM: usize = 2;
pub const COORDINATE_TO: usize = 3;
pub const ORIGINAL_COORDINATE_TO: usize = 4;
/// `Entry::phase` bit: COORDINATE_FROM arrived as a parameter.
pub const PH_FROM_WRITTEN: u8 = 1 << 0;
/// `Entry::phase` bit: COORDINATE_TO (and with it the original) arrived as a parameter.
pub const PH_TO_WRITTEN: u8 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::label("gotoLabelOnFallDown", GOTO_ON_FALL_DOWN),
    Field::new("coordinateFrom", COORDINATE_FROM, FieldKind::Coord, 0).written(PH_FROM_WRITTEN),
    Field::new("coordinateTo", COORDINATE_TO, FieldKind::Coord, 0),
    Field::new("coordinate", ORIGINAL_COORDINATE_TO, FieldKind::Coord, 0).written(PH_TO_WRITTEN),
];
pub const UNSET: &[&str] =
    &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "direction", "ballAndChainReRollSetting"];

/// The coordinate word holds a square.
fn held(word: i16, written: bool) -> bool {
    word != Coord::NONE.pack() && (word != 0 || written)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.players[slot as usize].has_prop(prop::MOVES_RANDOMLY) {
        return Flow::Next;
    }
    if !held(e.p[COORDINATE_FROM], e.phase & PH_FROM_WRITTEN != 0) {
        return Flow::Next;
    }
    if !held(e.p[ORIGINAL_COORDINATE_TO], e.phase & PH_TO_WRITTEN != 0) {
        return Flow::Next;
    }
    // The scatter roll.
    Flow::Unported
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::CoordinateFrom => {
            e.p[COORDINATE_FROM] = p.v as i16;
            e.phase |= PH_FROM_WRITTEN;
        }
        ParamKey::CoordinateTo => {
            e.p[COORDINATE_TO] = p.v as i16;
            e.p[ORIGINAL_COORDINATE_TO] = p.v as i16;
            e.phase |= PH_TO_WRITTEN;
        }
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::GotoLabelOnFallDown => e.p[GOTO_ON_FALL_DOWN] = p.v as i16,
        // A setting (a string) cannot be held; "none" needs no word.
        ParamKey::BallAndChainRrSetting if p.v != NONE as i32 => return Recv::Unknown,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, SkillId, StepId};
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::state::{PlayerData, Position, SkillSet};

    const P: u8 = 3;

    fn game(skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[P as usize] = PlayerData::new([3, 7, 3, 0, 8], set, SkillSet::EMPTY, PropSet::EMPTY);
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.acting.slot = P;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn with_step(from: Coord, to: Coord) -> Entry {
        let mut e = Entry::new(StepId::MoveBallAndChain);
        set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: from.pack() as i32 });
        set_param(&mut e, &Param { key: ParamKey::CoordinateTo, v: to.pack() as i32 });
        e
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let before = ctx.dice.calls;
        let flow = start(ctx, e, &mut Box::new(Fx::new()));
        assert_eq!(ctx.dice.calls, before, "the ported paths draw no die");
        flow
    }

    /// An ordinary mover is not scattered, whatever the step holds.
    #[test]
    fn a_player_that_does_not_move_randomly_goes_on() {
        let mut ctx = game(&[]);
        assert_eq!(run(&mut ctx, &mut with_step(Coord::new(5, 5), Coord::new(6, 5))), Flow::Next);
        ctx.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut ctx, &mut with_step(Coord::new(5, 5), Coord::new(6, 5))), Flow::Next);
    }

    /// A Ball and Chain player: without the coordinates the next step, with them the scatter
    /// (unported).
    #[test]
    fn a_ball_and_chain_player_scatters_only_with_both_coordinates() {
        let mut ctx = game(&[SkillId::BallAndChain]);
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::MoveBallAndChain)), Flow::Next);
        let mut e = Entry::new(StepId::MoveBallAndChain);
        set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        let mut e = Entry::new(StepId::MoveBallAndChain);
        set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::NONE.pack() as i32 });
        set_param(&mut e, &Param { key: ParamKey::CoordinateTo, v: Coord::new(6, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(run(&mut ctx, &mut with_step(Coord::new(5, 5), Coord::new(6, 5))), Flow::Unported);
        // Square (0, 0) that came as a parameter is a square.
        assert_eq!(run(&mut ctx, &mut with_step(Coord::new(0, 0), Coord::new(0, 1))), Flow::Unported);
    }

    /// `set_parameter`: COORDINATE_TO is also the original target; a real re-roll setting
    /// cannot be held.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = with_step(Coord::new(5, 5), Coord::new(6, 5));
        for (key, at) in [(ParamKey::GotoLabelOnEnd, GOTO_ON_END), (ParamKey::GotoLabelOnFallDown, GOTO_ON_FALL_DOWN)] {
            assert_eq!(set_param(&mut e, &Param { key, v: Label::FALL_DOWN as i32 }), Recv::Pass);
            assert_eq!(e.p[at], Label::FALL_DOWN as i16);
        }
        assert_eq!(Coord::unpack(e.p[COORDINATE_FROM]), Coord::new(5, 5));
        assert_eq!(Coord::unpack(e.p[COORDINATE_TO]), Coord::new(6, 5));
        assert_eq!(Coord::unpack(e.p[ORIGINAL_COORDINATE_TO]), Coord::new(6, 5));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallAndChainRrSetting, v: NONE as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallAndChainRrSetting, v: 2 }), Recv::Unknown);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
