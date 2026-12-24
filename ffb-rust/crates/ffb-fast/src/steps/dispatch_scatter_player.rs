//! bb2025 `StepDispatchScatterPlayer`:
//! `ffb-engine/src/step/bb2025/ttm/step_dispatch_scatter_player.rs`, on the newest revision
//! (BULLSEYE_SCATTER_CHOICE and ILL_CARRY_YOU on: PASS_RESULT goes out in USING_BULLSEYE's
//! place, IS_CARRIED_PLAYER false goes out, a stored `usingBullseye` no longer skips the throw
//! scatter).
//!
//! Ported: all of it. A fumbled kick goes on (the engine only reports it); otherwise the
//! ScatterPlayer sequence is pushed from the thrower's square (with the throw scatter unless the
//! throw was fumbled; led by the Swoop step for a thrown player who scatters in a single
//! direction, usable in the state he had before the throw, on a throw scatter) and PASS_RESULT,
//! IS_KICKED_PLAYER, OLD_DEFENDER_STATE and IS_CARRIED_PLAYER go out.
//!
//! Payload: the thrown player's state and his state before the throw (`PlayerState` ids, 0 =
//! none), the thrown player (slot + 1), and one word with `thrown_player_has_ball`,
//! `is_kicked_player` and the pass result (0 = FUMBLE, the engine step's default).
//! `usingBullseye` is not written by the newest revision and is not held (USING_BULLSEYE is
//! stored by the engine and never read there).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const THROWN_STATE: usize = 0;
pub const OLD_STATE: usize = 1;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 2;
/// Bit 0: `thrown_player_has_ball`. Bit 1: `is_kicked_player`. Bits 2 and 3: the pass result
/// ([`RESULT_NAMES`]).
pub const FLAGS: usize = 3;

pub const F_HAS_BALL: i16 = 1 << 0;
pub const F_KICKED: i16 = 1 << 1;
const RESULT_SHIFT: u8 = 2;
const RESULT_MASK: i16 = 3 << RESULT_SHIFT;

/// `step_json::pass_result`, FUMBLE (the default) first.
pub const RESULT_NAMES: &[&str] = &["FUMBLE", "ACCURATE", "INACCURATE"];
/// The payload codes of [`RESULT_NAMES`].
pub const R_FUMBLE: i16 = 0;
pub const R_ACCURATE: i16 = 1;
pub const R_INACCURATE: i16 = 2;

/// `Entry::phase`: the step holds a thrown player state (a state of id 0 is one).
pub const PH_STATE: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0).written(PH_STATE),
    Field::new("oldDefenderState", OLD_STATE, FieldKind::State, 0),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::bit("thrownPlayerHasBall", FLAGS, 0),
    Field::bit("isKickedPlayer", FLAGS, 1),
    Field::new("passResult", FLAGS, FieldKind::Names(RESULT_NAMES), 0).packed(RESULT_SHIFT, 2),
];
pub const UNSET: &[&str] = &["usingBullseye"];

/// The payload code of a PASS_RESULT value (the `PassOutcome` discriminant: 0 complete, 1
/// inaccurate, 2 fumble).
pub const fn result_code(v: i32) -> Option<i16> {
    match v {
        0 => Some(R_ACCURATE),
        1 => Some(R_INACCURATE),
        2 => Some(R_FUMBLE),
        _ => None,
    }
}

/// The PASS_RESULT value of a payload code.
pub const fn result_value(code: i16) -> i32 {
    match code {
        R_ACCURATE => 0,
        R_INACCURATE => 1,
        _ => 2,
    }
}

/// `Player::has_usable_skill_property(property, state)` with an optional state: the property,
/// standing and not distracted.
pub fn usable_in(pos: &crate::state::Position, slot: Slot, property: crate::props::Prop, state: i16) -> bool {
    let s = crate::steps::block_ball_and_chain::word_state(state);
    state != 0 && pos.players[slot as usize].has_prop(property) && s.is_standing() && !s.is_distracted()
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let result = (e.p[FLAGS] & RESULT_MASK) >> RESULT_SHIFT;
    let kicked = e.p[FLAGS] & F_KICKED != 0;
    if result == R_FUMBLE && kicked {
        return Flow::Next;
    }
    let thrower = pos.acting.slot;
    let thrower_coordinate = if thrower == NO_SLOT { Coord::NONE } else { pos.board.coord(thrower) };
    let thrown = if e.p[THROWN] == 0 { NO_SLOT } else { (e.p[THROWN] - 1) as Slot };
    let single_direction =
        thrown != NO_SLOT && usable_in(pos, thrown, prop::TTM_SCATTERS_IN_SINGLE_DIRECTION, e.p[OLD_STATE]);
    let throw_scatter = result != R_FUMBLE;
    seqs::scatter_player(
        fx,
        &seqs::ScatterPlayerParams {
            thrown_player: thrown,
            thrown_player_state: if e.phase & PH_STATE != 0 { Some(crate::steps::block_ball_and_chain::word_state(e.p[THROWN_STATE]).0 as i32) } else { None },
            thrown_player_has_ball: e.p[FLAGS] & F_HAS_BALL != 0,
            thrown_player_coordinate: thrower_coordinate,
            throw_scatter,
            has_swoop: throw_scatter && single_direction,
        },
    );
    fx.publish(ParamKey::PassResultParam, result_value(result));
    fx.publish(ParamKey::IsKickedPlayer, kicked as i32);
    fx.publish(ParamKey::OldDefenderState, crate::steps::block_ball_and_chain::word_state(e.p[OLD_STATE]).0 as i32);
    fx.publish(ParamKey::IsCarriedPlayer, 0);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId => {
            e.p[THROWN] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            }
        }
        ParamKey::ThrownPlayerState => match state_word(p.v) {
            Some(w) => {
                e.p[THROWN_STATE] = w;
                e.phase |= PH_STATE;
            }
            None => return Recv::Unknown,
        },
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::ThrownPlayerHasBall => e.p[FLAGS] = e.p[FLAGS] & !F_HAS_BALL | if p.v != 0 { F_HAS_BALL } else { 0 },
        ParamKey::IsKickedPlayer => e.p[FLAGS] = e.p[FLAGS] & !F_KICKED | if p.v != 0 { F_KICKED } else { 0 },
        ParamKey::PassResultParam => match result_code(p.v) {
            Some(code) => e.p[FLAGS] = e.p[FLAGS] & !RESULT_MASK | code << RESULT_SHIFT,
            None => return Recv::Unknown,
        },
        // Stored by the engine and read only before BULLSEYE_SCATTER_CHOICE.
        ParamKey::UsingBullseye => {}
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
    use crate::pstate::{PState, BIT_ACTIVE, BIT_HYPNOTIZED, MOVING, PICKED_UP, PRONE, STANDING};
    use crate::state::Position;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(PICKED_UP | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step(result: i32) -> Entry {
        let mut e = Entry::new(StepId::DispatchScatterPlayer);
        for (key, v) in [
            (ParamKey::ThrownPlayerId, MATE as i32),
            (ParamKey::ThrownPlayerState, (PICKED_UP | BIT_ACTIVE) as i32),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
            (ParamKey::PassResultParam, result),
        ] {
            assert_eq!(give(&mut e, key, v), Recv::Pass);
        }
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn scatter_seq(throw_scatter: bool, has_ball: bool) -> Vec<Entry> {
        swoop_seq(throw_scatter, has_ball, false)
    }

    fn swoop_seq(throw_scatter: bool, has_ball: bool, has_swoop: bool) -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        seqs::scatter_player(
            &mut fx,
            &seqs::ScatterPlayerParams {
                thrown_player: MATE,
                thrown_player_state: Some((PICKED_UP | BIT_ACTIVE) as i32),
                thrown_player_has_ball: has_ball,
                thrown_player_coordinate: Coord::new(10, 7),
                throw_scatter,
                has_swoop,
            },
        );
        fx.pushed().to_vec()
    }

    /// `default_pass_result_is_fumble`: a fresh entry holds FUMBLE.
    #[test]
    fn a_fresh_entry_holds_a_fumble() {
        let e = Entry::new(StepId::DispatchScatterPlayer);
        assert_eq!((e.p[FLAGS] & RESULT_MASK) >> RESULT_SHIFT, R_FUMBLE);
        assert_eq!(RESULT_NAMES[R_FUMBLE as usize], "FUMBLE");
        for v in 0..3 {
            assert_eq!(result_value(result_code(v).unwrap()), v);
        }
    }

    /// `fumble_kicked_returns_next_step`: nothing is pushed or published.
    #[test]
    fn a_fumbled_kick_goes_on() {
        let mut c = game();
        let mut e = step(2);
        give(&mut e, ParamKey::IsKickedPlayer, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty() && published(&fx).is_empty());
    }

    /// `accurate_pass_pushes_scatter_player_sequence`,
    /// `the_bb2025_scatter_sequence_never_carries_a_deviate`,
    /// `the_pass_result_goes_on_to_the_scatter_from_the_switch_on`: the sequence from the
    /// thrower's square, with the throw scatter unless the throw was fumbled; the four
    /// parameters.
    #[test]
    fn the_scatter_sequence_is_pushed_from_the_throwers_square() {
        for (result, throw_scatter) in [(0, true), (1, true), (2, false)] {
            let mut c = game();
            let mut e = step(result);
            give(&mut e, ParamKey::ThrownPlayerHasBall, 1);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(fx.pushed(), &scatter_seq(throw_scatter, true)[..], "{result}");
            assert_eq!(fx.pushed().len(), 9);
            assert_eq!(fx.pushed()[0].step, StepId::InitScatterPlayer);
            assert_eq!(
                published(&fx),
                vec![
                    (ParamKey::PassResultParam, result),
                    (ParamKey::IsKickedPlayer, 0),
                    (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
                    (ParamKey::IsCarriedPlayer, 0),
                ]
            );
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// `standing_undistracted_swoop_player_scatters_single_direction`,
    /// `hypnotized_not_confused_thrown_player_is_still_distracted`: the Swoop step leads the
    /// sequence of a standing, undistracted swooper on a throw scatter; a swooper who was prone
    /// or distracted, or whose throw was fumbled, scatters as every other player.
    #[test]
    fn a_swooping_player_gets_the_swoop_step() {
        let swooper = |old: u32, result: i32| {
            let mut c = game();
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::Swoop);
            c.pos.players[MATE as usize].set_skills(skills);
            let mut e = step(result);
            give(&mut e, ParamKey::OldDefenderState, old as i32);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            fx.pushed().to_vec()
        };
        assert_eq!(swooper(STANDING | BIT_ACTIVE, 0), swoop_seq(true, false, true));
        assert_eq!(swooper(STANDING | BIT_ACTIVE, 1), swoop_seq(true, false, true));
        assert_eq!(swooper(STANDING | BIT_ACTIVE, 0)[0].step, StepId::Swoop);
        assert_eq!(swooper(STANDING | BIT_ACTIVE, 2), swoop_seq(false, false, false));
        assert_eq!(swooper(STANDING | BIT_HYPNOTIZED, 0), swoop_seq(true, false, false));
        assert_eq!(swooper(PRONE, 0), swoop_seq(true, false, false));
    }
}
