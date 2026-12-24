//! `StepTrapDoor`: `ffb-engine/src/step/mixed/move_/step_trap_door.rs`.
//!
//! The engine step takes the last player published as PLAYER_ENTERING_SQUARE who stands on a
//! trap door; without one it goes on. The only code of the engine that makes trap doors is the
//! Treacherous Trapdoor prayer (`inducements/mixed/prayers/treacherous_trapdoor_handler.rs`),
//! always on the same two squares, (6,1) and (19,13): `Position` holds them as one flag
//! (`g.trap_doors`).
//!
//! Ported: no trap doors on the field, or nobody stands on either of the two squares. Then no
//! player the step could hold stands on a trap door, and the step goes on and changes nothing.
//!
//! Unported: the trap doors are on the field and a player stands on one of the two squares.
//! The list of entering players is not held (the engine's JSON does not write it either), so
//! this is unported even when the player there never entered the square in this sequence; the
//! roll, its re-roll and the fall are not ported.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): `playerWasPushed`
//! and `thrownPlayerHasBall` (the value + 1, 0 = not given). `playerId` is not held: `start`
//! does not need it for the ported path.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const PLAYER_WAS_PUSHED: usize = 0;
/// 0 = `None`, 1 = `Some(false)`, 2 = `Some(true)`.
pub const THROWN_PLAYER_HAS_BALL: usize = 1;

/// The two squares of `TRAPDOOR_COORDINATES`.
pub const TRAP_DOOR_SQUARES: [Coord; 2] = [Coord::new(19, 13), Coord::new(6, 1)];

/// `playerId` is a known key whose value no payload word takes: it is listed first on a word
/// the next field overwrites (`FieldKind::NonEmpty` loads 0 for it).
pub const FIELDS: &[Field] = &[
    Field::new("playerId", PLAYER_WAS_PUSHED, FieldKind::NonEmpty, 0),
    Field::flag("playerWasPushed", PLAYER_WAS_PUSHED),
    Field::flag("thrownPlayerHasBall", THROWN_PLAYER_HAS_BALL).plus_one(),
];
/// `AbstractStepWithReRoll`'s keys.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    // No trap door on the field: no player the step holds stands on one.
    if !ctx.pos.g.trap_doors {
        return Flow::Next;
    }
    let board = &ctx.pos.board;
    if TRAP_DOOR_SQUARES.iter().any(|c| board.count_at(*c) != 0) {
        // Whether this player entered the square in this sequence is not held.
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // The engine keeps the id; `start` here looks at the two squares themselves.
        ParamKey::PlayerEnteringSquare => Recv::Consumed,
        ParamKey::ThrownPlayerHasBall => {
            e.p[THROWN_PLAYER_HAS_BALL] = 1 + (p.v != 0) as i16;
            Recv::Pass
        }
        ParamKey::PlayerWasPushed => {
            e.p[PLAYER_WAS_PUSHED] = (p.v != 0) as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::Position;

    const P1: u8 = 3;

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let before = *e;
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        assert_eq!(*e, before);
        flow
    }

    fn game() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// `no_player_id_returns_next`, `player_not_on_trap_door_returns_next`.
    #[test]
    fn nobody_on_the_two_squares_goes_on() {
        let mut c = game();
        assert_eq!(run(&mut c, &mut Entry::new(StepId::TrapDoor)), Flow::Next);
        c.pos.board.set_coord(P1, Coord::new(5, 5));
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE));
        c.pos.board.set_coord(40, Coord::new(6, 2));
        c.pos.board.set_state(40, PState(PRONE));
        let mut e = Entry::new(StepId::TrapDoor);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerEnteringSquare, v: P1 as i32 }), Recv::Consumed);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
    }

    /// A player on either square: unported with the trap doors on the field (the entering
    /// players are not held); without trap doors the step goes on.
    #[test]
    fn a_player_on_one_of_the_two_squares_is_unported_with_trap_doors_only() {
        for sq in TRAP_DOOR_SQUARES {
            for state in [STANDING | BIT_ACTIVE, PRONE] {
                let mut c = game();
                c.pos.board.set_coord(P1, sq);
                c.pos.board.set_state(P1, PState(state));
                assert_eq!(run(&mut c, &mut Entry::new(StepId::TrapDoor)), Flow::Next);
                c.pos.g.trap_doors = true;
                assert_eq!(run(&mut c, &mut Entry::new(StepId::TrapDoor)), Flow::Unported);
            }
        }
        // The trap doors with nobody on them.
        let mut c = game();
        c.pos.g.trap_doors = true;
        c.pos.board.set_coord(P1, Coord::new(6, 2));
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE));
        assert_eq!(run(&mut c, &mut Entry::new(StepId::TrapDoor)), Flow::Next);
    }

    /// PLAYER_ENTERING_SQUARE and PLAYER_WAS_PUSHED are consumed, THROWN_PLAYER_HAS_BALL is not.
    #[test]
    fn the_parameters_are_stored_and_consumed_as_in_the_engine() {
        let mut e = Entry::new(StepId::TrapDoor);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerEnteringSquare, v: P1 as i32 }), Recv::Consumed);
        assert_eq!(e, Entry::new(StepId::TrapDoor));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerWasPushed, v: 1 }), Recv::Consumed);
        assert_eq!(e.p[PLAYER_WAS_PUSHED], 1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerWasPushed, v: 0 }), Recv::Consumed);
        assert_eq!(e.p[PLAYER_WAS_PUSHED], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerHasBall, v: 1 }), Recv::Pass);
        assert_eq!(e.p[THROWN_PLAYER_HAS_BALL], 2);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerHasBall, v: 0 }), Recv::Pass);
        assert_eq!(e.p[THROWN_PLAYER_HAS_BALL], 1);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
