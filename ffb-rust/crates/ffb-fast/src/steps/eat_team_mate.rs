//! `StepEatTeamMate`: `ffb-engine/src/step/action/ttm/step_eat_team_mate.rs`, the team-mate
//! an Always Hungry thrower eats (the failure label of StepAlwaysHungry).
//!
//! Ported: all of it. With a thrown player and his coordinate: the ball on that square starts
//! moving (END_TURN, CATCH_SCATTER_THROW_IN_MODE scatter ball); the injury result
//! (`injury::eaten`: RIP, no dice) and THROWN_PLAYER_COORDINATE none are published; the next
//! step either way. The step never waits (`handle_command` = `start`, not reached here).
//!
//! Not held: the sound.
//!
//! Payload: the thrown player's coordinate (held when `PH_COORDINATE` is set), the thrown
//! player (slot + 1, 0 = none).

use crate::board::{Slot, SLOTS};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::injury::eaten;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const COORDINATE: usize = 0;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 1;
/// `Entry::phase`: the step holds the thrown player's coordinate.
pub const PH_COORDINATE: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 || e.phase & PH_COORDINATE == 0 {
        return Flow::Next;
    }
    let thrown = (e.p[THROWN] - 1) as Slot;
    let coord = Coord::unpack(e.p[COORDINATE]);
    let pos = &mut ctx.pos;
    if pos.g.ball == coord {
        pos.g.ball_moving = true;
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
    }
    fx.publish(ParamKey::InjuryResult, eaten(thrown).pack());
    fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[COORDINATE] = 0;
                e.phase &= !PH_COORDINATE;
            } else {
                e.p[COORDINATE] = c.pack();
                e.phase |= PH_COORDINATE;
            }
        }
        ParamKey::ThrownPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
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
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::Path;
    use crate::injury::{kind, Injury};
    use crate::pstate::RIP;
    use crate::state::Position;

    const MATE: Slot = 2;
    const AT: Coord = Coord::new(5, 5);

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.board.set_coord(MATE, AT);
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::EatTeamMate);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerCoordinate, v: AT.pack() as i32 }), Recv::Pass);
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `no_thrown_player_does_nothing_returns_next`: nothing published; without the coordinate
    /// neither.
    #[test]
    fn without_a_thrown_player_nothing_happens() {
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::EatTeamMate), &mut fx), Flow::Next);
        let mut e = Entry::new(StepId::EatTeamMate);
        set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: MATE as i32 });
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(published(&fx).is_empty());
    }

    /// `valid_player_publishes_injury_and_clears_coord`, `ball_not_at_thrown_coord_does_not_scatter`:
    /// the RIP result with the armour broken and THROWN_PLAYER_COORDINATE none; no die.
    #[test]
    fn the_eaten_player_is_published_dead() {
        let mut c = game();
        c.pos.g.ball = Coord::new(3, 3);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        let p = published(&fx);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].0, ParamKey::InjuryResult);
        let i = Injury::unpack(p[0].1).unwrap();
        assert_eq!((i.defender, i.base, i.armor_broken, i.mode, i.kind, i.request), (MATE, RIP, true, ApothecaryMode::ThrownPlayer, kind::EAT_PLAYER, false));
        assert_eq!(p[1], (ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32));
        assert!(!c.pos.g.ball_moving);
        assert_eq!(c.dice.calls, 0);
    }

    /// `ball_at_thrown_coord_triggers_scatter_and_end_turn`.
    #[test]
    fn the_ball_on_the_square_scatters_and_the_turn_ends() {
        let mut c = game();
        c.pos.g.ball = AT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert!(c.pos.g.ball_moving);
        let p = published(&fx);
        assert_eq!(p[0], (ParamKey::EndTurn, 1));
        assert_eq!(p[1], (ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1));
        assert_eq!(p[2].0, ParamKey::InjuryResult);
    }

    /// `thrown_player_id_parameter_accepted`, `thrown_player_coordinate_parameter_accepted`.
    #[test]
    fn the_parameters_are_held() {
        let e = step();
        assert_eq!((e.p[THROWN], Coord::unpack(e.p[COORDINATE]), e.phase), (MATE as i16 + 1, AT, PH_COORDINATE));
        let mut e = step();
        set_param(&mut e, &Param { key: ParamKey::ThrownPlayerCoordinate, v: Coord::NONE.pack() as i32 });
        set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: NO_PLAYER as i32 });
        assert_eq!(e, Entry::new(StepId::EatTeamMate));
    }
}
