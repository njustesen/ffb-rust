//! bb2025 `StepEndScatterPlayer`:
//! `ffb-engine/src/step/bb2025/ttm/step_end_scatter_player.rs`, on the newest revision
//! (ILL_CARRY_YOU on).
//!
//! Ported in full: a thrown player who still has a coordinate (he landed on another player)
//! scatters on: the ScatterPlayer sequence without the throw scatter is pushed from that
//! coordinate, and IS_KICKED_PLAYER (only when true), OLD_DEFENDER_STATE and
//! IS_CARRIED_PLAYER go out. Otherwise the step goes on.
//!
//! The thrown player's id, ball and state are consumed; his coordinate, the old state and the
//! two flags are stored and passed on.
//!
//! Payload: the thrown player's state and his state before the throw (`PlayerState` ids; held
//! when `PH_STATE` / `PH_OLD` of `Entry::phase` are set), his coordinate (held with
//! `PH_COORDINATE`), the flags, the thrown player (slot + 1).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const THROWN_STATE: usize = 0;
pub const OLD_STATE: usize = 1;
pub const COORDINATE: usize = 2;
pub const FLAGS: usize = 3;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 4;

pub const F_HAS_BALL: i16 = 1 << 0;
pub const F_KICKED: i16 = 1 << 1;
pub const F_CARRIED: i16 = 1 << 2;

pub const PH_COORDINATE: u8 = 1 << 0;
pub const PH_STATE: u8 = 1 << 1;
pub const PH_OLD: u8 = 1 << 2;

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0).written(PH_STATE),
    Field::new("oldDefenderState", OLD_STATE, FieldKind::State, 0).written(PH_OLD),
    Field::new("thrownPlayerCoordinate", COORDINATE, FieldKind::Coord, 0).written(PH_COORDINATE),
    Field::bit("thrownPlayerHasBall", FLAGS, 0),
    Field::bit("isKickedPlayer", FLAGS, 1),
    Field::bit("isCarriedPlayer", FLAGS, 2),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

fn flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 || e.phase & PH_STATE == 0 || e.phase & PH_COORDINATE == 0 {
        return Flow::Next;
    }
    seqs::scatter_player(
        fx,
        &seqs::ScatterPlayerParams {
            thrown_player: (e.p[THROWN] - 1) as Slot,
            thrown_player_state: Some(crate::steps::block_ball_and_chain::word_state(e.p[THROWN_STATE]).0 as i32),
            thrown_player_has_ball: e.p[FLAGS] & F_HAS_BALL != 0,
            thrown_player_coordinate: Coord::unpack(e.p[COORDINATE]),
            throw_scatter: false,
            has_swoop: false,
        },
    );
    if e.p[FLAGS] & F_KICKED != 0 {
        fx.publish(ParamKey::IsKickedPlayer, 1);
    }
    fx.publish(ParamKey::OldDefenderState, if e.phase & PH_OLD != 0 { crate::steps::block_ball_and_chain::word_state(e.p[OLD_STATE]).0 as i32 } else { 0 });
    fx.publish(ParamKey::IsCarriedPlayer, (e.p[FLAGS] & F_CARRIED != 0) as i32);
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId | ParamKey::KickedPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 || p.v == NO_SLOT as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            };
            Recv::Consumed
        }
        ParamKey::ThrownPlayerHasBall | ParamKey::KickedPlayerHasBall => {
            flag(e, F_HAS_BALL, p.v != 0);
            Recv::Consumed
        }
        ParamKey::ThrownPlayerState | ParamKey::KickedPlayerState => match state_word(p.v) {
            Some(w) => {
                e.p[THROWN_STATE] = w;
                e.phase |= PH_STATE;
                Recv::Consumed
            }
            None => Recv::Unknown,
        },
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => {
                e.p[OLD_STATE] = w;
                e.phase |= PH_OLD;
                Recv::Pass
            }
            None => Recv::Unknown,
        },
        ParamKey::ThrownPlayerCoordinate | ParamKey::KickedPlayerCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if c.is_none() {
                e.p[COORDINATE] = 0;
                e.phase &= !PH_COORDINATE;
            } else {
                e.p[COORDINATE] = c.pack();
                e.phase |= PH_COORDINATE;
            }
            Recv::Pass
        }
        ParamKey::IsKickedPlayer => {
            flag(e, F_KICKED, p.v != 0);
            Recv::Pass
        }
        ParamKey::IsCarriedPlayer => {
            flag(e, F_CARRIED, p.v != 0);
            Recv::Pass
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
    use crate::pstate::{BIT_ACTIVE, IN_THE_AIR, STANDING};
    use crate::state::Position;

    const MATE: Slot = 2;

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `start_returns_next_step`, `no_push_when_coordinate_is_none`,
    /// `no_push_when_state_is_none`: nothing is pushed without all three.
    #[test]
    fn without_a_coordinate_the_scatter_is_over() {
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::EndScatterPlayer), &mut fx), Flow::Next);
        let mut e = Entry::new(StepId::EndScatterPlayer);
        give(&mut e, ParamKey::ThrownPlayerId, MATE as i32);
        give(&mut e, ParamKey::ThrownPlayerState, (IN_THE_AIR | BIT_ACTIVE) as i32);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::new(5, 5).pack() as i32);
        give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut e = Entry::new(StepId::EndScatterPlayer);
        give(&mut e, ParamKey::ThrownPlayerId, MATE as i32);
        give(&mut e, ParamKey::ThrownPlayerCoordinate, Coord::new(5, 5).pack() as i32);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty() && published(&fx).is_empty());
    }

    /// `pushes_scatter_sequence_when_all_conditions_met`,
    /// `publishes_is_kicked_player_when_kicked`, `publishes_old_defender_state`: the bounce
    /// sequence from the stored coordinate.
    #[test]
    fn a_player_with_a_coordinate_scatters_on() {
        for kicked in [false, true] {
            let mut c = ctx();
            let mut e = Entry::new(StepId::EndScatterPlayer);
            let at = Coord::new(8, 3);
            give(&mut e, ParamKey::ThrownPlayerId, MATE as i32);
            give(&mut e, ParamKey::ThrownPlayerState, (IN_THE_AIR | BIT_ACTIVE) as i32);
            give(&mut e, ParamKey::ThrownPlayerHasBall, 1);
            give(&mut e, ParamKey::ThrownPlayerCoordinate, at.pack() as i32);
            give(&mut e, ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32);
            give(&mut e, ParamKey::IsKickedPlayer, kicked as i32);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let mut want = Box::new(Fx::new());
            seqs::scatter_player(
                &mut want,
                &seqs::ScatterPlayerParams {
                    thrown_player: MATE,
                    thrown_player_state: Some((IN_THE_AIR | BIT_ACTIVE) as i32),
                    thrown_player_has_ball: true,
                    thrown_player_coordinate: at,
                    throw_scatter: false,
                    has_swoop: false,
                },
            );
            assert_eq!(fx.pushed(), want.pushed());
            assert_eq!(fx.pushed().len(), 9);
            let mut params = vec![(ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32), (ParamKey::IsCarriedPlayer, 0)];
            if kicked {
                params.insert(0, (ParamKey::IsKickedPlayer, 1));
            }
            assert_eq!(published(&fx), params);
        }
    }

    /// `consumes_parameter`: the id, the ball and the state (and their KICKED twins) are
    /// consumed, the rest is passed on.
    #[test]
    fn three_parameters_are_consumed() {
        let mut e = Entry::new(StepId::EndScatterPlayer);
        for key in [
            ParamKey::ThrownPlayerId,
            ParamKey::KickedPlayerId,
            ParamKey::ThrownPlayerHasBall,
            ParamKey::KickedPlayerHasBall,
            ParamKey::ThrownPlayerState,
            ParamKey::KickedPlayerState,
        ] {
            assert_eq!(give(&mut e, key, 1), Recv::Consumed, "{key:?}");
        }
        for key in [
            ParamKey::ThrownPlayerCoordinate,
            ParamKey::KickedPlayerCoordinate,
            ParamKey::OldDefenderState,
            ParamKey::IsKickedPlayer,
            ParamKey::IsCarriedPlayer,
            ParamKey::EndTurn,
        ] {
            assert_eq!(give(&mut e, key, 1), Recv::Pass, "{key:?}");
        }
        assert_eq!(e.p[FLAGS], F_HAS_BALL | F_KICKED | F_CARRIED);
    }
}
