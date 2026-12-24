//! bb2025 `StepEndThrowTeamMate`: `ffb-engine/src/step/bb2025/ttm/step_end_throw_team_mate.rs`,
//! the last step of the ThrowTeamMate sequence.
//!
//! Ported: `execute_step` (the pass coordinate, the defender and the thrower are cleared; a
//! thrown player with a coordinate gets his state and square back, and the ball with him; the
//! EndPlayerAction sequence), and the nine parameters, all consumed.
//!
//! Unported: the move a failed Blood Lust asks for (`bloodlust_action` with a suffering
//! player); the `SelectPlayer` command (the step does not wait).
//!
//! Payload: the thrown player's state and the old state (`PlayerState` ids, 0 = none, which
//! the step reads as "no state" as it reads an id of 0), the thrown player's coordinate (held
//! when `PH_COORDINATE` of `Entry::phase` is set), the flags with the thrown player (slot + 1)
//! above them, the Blood Lust action (discriminant + 1).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind, NONE, NO_PLAYER};

pub const THROWN_STATE: usize = 0;
pub const OLD_STATE: usize = 1;
pub const COORDINATE: usize = 2;
/// Bits 0 to 3: the flags. Bits 4 to 10: the thrown player, slot + 1 (0 = none).
pub const FLAGS: usize = 3;
/// `bloodlust_action`: discriminant + 1, 0 = none.
pub const BLOODLUST_ACTION: usize = 4;

pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const F_HAS_BALL: i16 = 1 << 2;
pub const F_CHECK_FORGO: i16 = 1 << 3;
const THROWN_SHIFT: u8 = 4;
const THROWN_MASK: i16 = 0x7f << THROWN_SHIFT;
/// `Entry::phase`: the step holds the thrown player's coordinate.
pub const PH_COORDINATE: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0),
    Field::new("oldDefenderState", OLD_STATE, FieldKind::State, 0),
    Field::new("thrownPlayerCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::bit("thrownPlayerHasBall", FLAGS, 2),
    Field::bit("checkForgo", FLAGS, 3),
    Field::new("thrownPlayerId", FLAGS, FieldKind::Player, 0).plus_one().packed(THROWN_SHIFT, 7),
    Field::new("playerAction", BLOODLUST_ACTION, FieldKind::PlayerAction, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

fn flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    pos.g.pass_coordinate = Coord::NONE;
    pos.g.defender = NO_SLOT;
    pos.g.thrower = NO_SLOT;
    let move_due_to_bloodlust = pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && e.p[BLOODLUST_ACTION] != 0;
    let thrown = (e.p[FLAGS] & THROWN_MASK) >> THROWN_SHIFT;
    if thrown != 0 && e.phase & PH_COORDINATE != 0 {
        let slot = (thrown - 1) as Slot;
        let coord = Coord::unpack(e.p[COORDINATE]);
        let ending = e.p[FLAGS] & F_END_PLAYER_ACTION != 0 || move_due_to_bloodlust;
        // (A state word is 0 exactly for id 0; the engine's `> 0` on the id.)
        if ending && e.p[OLD_STATE] != 0 {
            pos.board.set_state(slot, crate::steps::block_ball_and_chain::word_state(e.p[OLD_STATE]));
        } else if e.p[THROWN_STATE] != 0 {
            pos.board.set_state(slot, crate::steps::block_ball_and_chain::word_state(e.p[THROWN_STATE]));
        }
        pos.board.set_coord(slot, coord);
        if e.p[FLAGS] & F_HAS_BALL != 0 {
            pos.g.ball = coord;
        }
    }
    if move_due_to_bloodlust {
        return Flow::Unported;
    }
    seqs::end_player_action(
        fx,
        &seqs::EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: e.p[FLAGS] & F_END_TURN != 0,
            check_forgo: e.p[FLAGS] & F_CHECK_FORGO != 0,
        },
    );
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`: every key the step accepts is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => flag(e, F_END_TURN, p.v != 0),
        ParamKey::EndPlayerAction => flag(e, F_END_PLAYER_ACTION, p.v != 0),
        ParamKey::ThrownPlayerHasBall => flag(e, F_HAS_BALL, p.v != 0),
        ParamKey::CheckForgo => flag(e, F_CHECK_FORGO, p.v != 0),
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
            let w = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            };
            e.p[FLAGS] = e.p[FLAGS] & !THROWN_MASK | w << THROWN_SHIFT;
        }
        ParamKey::ThrownPlayerState => match state_word(p.v) {
            Some(w) => e.p[THROWN_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::BloodLustAction => {
            if p.v == NONE as i32 {
                e.p[BLOODLUST_ACTION] = 0;
            } else if p.v >= 0 && (p.v as usize) < PlayerAction::COUNT {
                e.p[BLOODLUST_ACTION] = p.v as i16 + 1;
            } else {
                return Recv::Unknown;
            }
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, PICKED_UP, PRONE, STANDING};
    use crate::state::Position;

    const MATE: Slot = 2;

    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.pass_coordinate = Coord::new(3, 3);
        pos.g.defender = MATE;
        pos.g.thrower = 1;
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn end_seq(end_turn: bool, check_forgo: bool) -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        seqs::end_player_action(
            &mut fx,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn, check_forgo },
        );
        fx.pushed().to_vec()
    }

    /// `default_start_pushes_end_player_action_sequence`, `start_clears_pass_coordinate_and_ids`.
    #[test]
    fn the_step_clears_the_throw_and_ends_the_action() {
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::EndThrowTeamMate);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.defender, c.pos.g.thrower), (Coord::NONE, NO_SLOT, NO_SLOT));
        assert_eq!(fx.pushed(), &end_seq(false, false)[..]);
        assert_eq!(c.dice.calls, 0);
    }

    /// The thrown player gets the thrown state (or, when the action ends, the old one), his
    /// square and the ball.
    #[test]
    fn the_thrown_player_is_put_back() {
        let old = PState(STANDING | BIT_ACTIVE);
        let landed = PState(PRONE);
        for ending in [false, true] {
            let mut c = ctx();
            c.pos.board.set_coord(MATE, Coord::new(11, 7));
            c.pos.board.set_state(MATE, PState(PICKED_UP | BIT_ACTIVE));
            let mut e = Entry::new(StepId::EndThrowTeamMate);
            for (key, v) in [
                (ParamKey::ThrownPlayerId, MATE as i32),
                (ParamKey::ThrownPlayerState, landed.0 as i32),
                (ParamKey::OldDefenderState, old.0 as i32),
                (ParamKey::ThrownPlayerCoordinate, Coord::new(14, 9).pack() as i32),
                (ParamKey::ThrownPlayerHasBall, 1),
                (ParamKey::EndPlayerAction, ending as i32),
                (ParamKey::EndTurn, 1),
                (ParamKey::CheckForgo, 1),
            ] {
                assert_eq!(give(&mut e, key, v), Recv::Consumed, "{key:?}");
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.pos.board.state(MATE), Some(if ending { old } else { landed }));
            assert_eq!(c.pos.board.coord(MATE), Coord::new(14, 9));
            assert_eq!(c.pos.g.ball, Coord::new(14, 9));
            assert_eq!(fx.pushed(), &end_seq(true, true)[..]);
        }
        // Without a coordinate nothing is put back.
        let mut c = ctx();
        c.pos.board.set_coord(MATE, Coord::new(11, 7));
        c.pos.board.set_state(MATE, PState(PICKED_UP | BIT_ACTIVE));
        let mut e = Entry::new(StepId::EndThrowTeamMate);
        give(&mut e, ParamKey::ThrownPlayerId, MATE as i32);
        give(&mut e, ParamKey::ThrownPlayerState, landed.0 as i32);
        give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::new(14, 9).pack() as i32);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        start(&mut c, &mut e, &mut fx);
        assert_eq!(c.pos.board.state(MATE), Some(PState(PICKED_UP | BIT_ACTIVE)));
        assert_eq!(c.pos.board.coord(MATE), Coord::new(11, 7));
    }

    /// `set_parameter_unknown_rejected`, and the Blood Lust move.
    #[test]
    fn other_parameters_pass_and_the_blood_lust_move_is_unported() {
        let mut e = Entry::new(StepId::EndThrowTeamMate);
        assert_eq!(give(&mut e, ParamKey::IsKickedPlayer, 1), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::EndThrowTeamMate));
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, PlayerAction::Move as i32), Recv::Consumed);
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, NONE as i32), Recv::Consumed);
        assert_eq!(e.p[BLOODLUST_ACTION], 0);
    }
}
