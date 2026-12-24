//! `StepDropDivingTackler`: `ffb-engine/src/step/mixed/move_/step_drop_diving_tackler.rs`.
//!
//! Ported: Diving Tackle was used and there is a defender: the tackler goes to the square left
//! (with the ball he holds; PLAYER_ENTERING_SQUARE), is placed prone (`injury::drop_player`,
//! mode DEFENDER, not eligible for Safe Pair of Hands; no armour roll) and the move squares are
//! redone. Then, and without Diving Tackle or a defender at once: the defender is published as
//! PLAYER_ID and cleared.
//!
//! Unported: a tackler `drop_player` does not hold (Ball and Chain), and move squares that
//! `update_move_squares` does not make (a jump, a pass block turn).
//!
//! Payload: using diving tackle, the square left (`Coord::pack`, 0 = none).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::geom::Coord;
use crate::injury::drop_player;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::rules::Ctx;
use crate::state::ap;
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
        // `update_player_and_ball_position`: the tackler goes to the square left, with the
        // ball he holds.
        if e.p[FROM] != 0 {
            let to = Coord::unpack(e.p[FROM]);
            let old = pos.board.coord(defender);
            if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
                pos.g.ball = to;
            }
            pos.board.set_coord(defender, to);
            fx.publish(ParamKey::PlayerEnteringSquare, defender as i32);
        }
        if drop_player(pos, fx, defender, false, ApothecaryMode::Defender).is_err() {
            return Flow::Unported;
        }
        if update_move_squares(pos, pos.acting.flag(ap::JUMPING)).is_err() {
            return Flow::Unported;
        }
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

    /// `with_diving_tackle_drops_defender`: the tackler goes to the square left with the ball
    /// he holds and lies prone there; the ball comes loose. No die.
    #[test]
    fn a_used_diving_tackle_moves_and_drops_the_tackler() {
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY });
        let mut e = Entry::new(StepId::DropDivingTackler);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 }), Recv::Pass);
        // No defender: nothing but the reset.
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.g.defender = 40;
        c.pos.board.set_coord(40, Coord::new(6, 6));
        c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        c.pos.g.ball = Coord::new(6, 6);
        c.pos.g.ball_in_play = true;
        // The tackler's team is not the playing one: no turnover.
        c.pos.g.home_playing = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.board.coord(40), Coord::new(5, 5));
        assert_eq!(c.pos.board.player_at(Coord::new(6, 6)), NO_SLOT);
        assert_eq!(c.pos.board.state(40).map(|s| (s.base(), s.is_active())), Some((PRONE, true)));
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(5, 5), true));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerEnteringSquare, v: 40 }));
        assert_eq!(
            fx.published(1),
            Some(Param {
                key: ParamKey::CatchScatterThrowInMode,
                v: crate::steps::catch_scatter_throw_in::mode::SCATTER_BALL as i32 - 1
            })
        );
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::PlayerId, v: 40 }));
        assert!(fx.published(3).is_none());
    }
}
