//! `StepMoveBallAndChain` (mixed, bb2020 + bb2025):
//! `ffb-engine/src/step/mixed/move_/step_move_ball_and_chain.rs`.
//!
//! Ported: a player that does not move randomly, and a Ball and Chain player whose step holds
//! no COORDINATE_FROM or no COORDINATE_TO: the next step. The scatter: a d6 throw-in direction
//! around the planned step, one square, added as a move square; on the pitch COORDINATE_TO is
//! published and, on a player, the acting player's move counts one more (rushing as
//! `is_next_move_going_for_it`), BLOCK_DEFENDER_ID is published and the step goes to its end
//! label. No re-roll is asked (no re-roll setting is held, and DODGE_BLOCK_SETTING asks none
//! without one), so the step never waits. Off the pitch: INJURY_TYPE crowd push (and END_TURN
//! for a player of the playing team) and the fall-down label. Unported: a re-roll setting.
//!
//! Payload: the two labels, COORDINATE_FROM, COORDINATE_TO, the original COORDINATE_TO. `phase`
//! bit 0 / bit 1: COORDINATE_FROM / COORDINATE_TO was written by a parameter. A new entry's
//! payload is all zero and zero is "no coordinate" (the engine step's default); square (0, 0),
//! whose packed word is zero too, is told apart by the bit. A stack loaded through `FIELDS`
//! has no bit: there square (0, 0) reads as "none". The scatter direction, the re-roll setting
//! and the re-roll fields are not held.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::is_next_move_going_for_it;
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, MoveSq};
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
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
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
    // The scatter roll: no direction is held (the step never waits, below), so it rolls.
    let from = Coord::unpack(e.p[COORDINATE_FROM]);
    let to = Coord::unpack(e.p[ORIGINAL_COORDINATE_TO]);
    let roll = ctx.dice.d6(RollKind::Scatter);
    let (dx, dy) = scatter_delta(from, to, roll);
    let new = Coord::new(from.x + dx, from.y + dy);
    // `ReportScatterPlayer(from, to, [direction], [roll], null)`: the throw-in direction.
    if D::RECORDS {
        let dir = crate::report::dir_code(dx as i32, dy as i32);
        ctx.dice.report(crate::report::Rep::ScatterPlayer { start: from, end: new, rolls: [roll as i8, 0, 0], dirs: [dir, 0, 0], n: 1, throw_scatter: 0 });
    }
    e.p[COORDINATE_TO] = new.pack();
    let pos = &mut ctx.pos;
    pos.move_squares.add(MoveSq { c: new, dodge: 0, gfi: 0 });
    // No re-roll is asked: the re-roll setting is "none" (any other answers `Recv::Unknown`) and
    // DODGE_BLOCK_SETTING asks none without a setting.
    if !new.is_on_pitch() {
        // Into the crowd: InjuryTypeCrowdPush to StepFallDown; a player of the playing team ends
        // the turn (CROWD_TURNOVER_BB2025).
        fx.publish(ParamKey::InjuryTypeName, crate::injury::fall::CROWD_PUSH);
        if pos.is_active_team(slot) {
            fx.publish(ParamKey::EndTurn, 1);
        }
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FALL_DOWN] as u8));
    }
    fx.publish(ParamKey::CoordinateTo, new.pack() as i32);
    let defender = pos.board.player_at(new);
    if defender != NO_SLOT {
        pos.acting.current_move += 1;
        let rush = is_next_move_going_for_it(pos);
        pos.acting.set_flag(ap::GOES_FOR_IT, rush);
        fx.publish(ParamKey::BlockDefenderId, defender as i32);
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    }
    Flow::Next
}

/// `interpret_throw_in_direction` of the base direction (east / west / south / north, from the
/// planned step) and `scatter_one_square`: the square's offset. A d6: 1-2 left of centre, 3-4
/// centre, 5-6 right of centre.
fn scatter_delta(from: Coord, to: Coord, roll: i32) -> (i8, i8) {
    let side = match roll {
        1 | 2 => 0,
        5 | 6 => 2,
        _ => 1,
    };
    let table: [(i8, i8); 3] = if from.x < to.x {
        [(1, -1), (1, 0), (1, 1)]
    } else if from.x > to.x {
        [(-1, 1), (-1, 0), (-1, -1)]
    } else if from.y < to.y {
        [(1, 1), (0, 1), (-1, 1)]
    } else {
        [(-1, -1), (0, -1), (1, -1)]
    };
    table[side]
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
        ParamKey::BallAndChainRrSetting if p.v != NONE as i32 => {
            // (m37 r8, class a) The fast core publishes the setting "none" only (init_moving).
            debug_assert!(false, "MoveBallAndChain: a re-roll setting other than none");
            return Recv::Unknown;
        }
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
        pos.players[P as usize] = PlayerData::new([3, 7, 3, 0, 8], set, PropSet::EMPTY);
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

    /// `no_coords_returns_next`, `ordinary_mover_without_ball_and_chain_is_skipped`: a Ball and
    /// Chain player without the coordinates is the next step and rolls nothing.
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
    }

    /// The scatter with a fixed d6.
    fn scatter(ctx: &mut Ctx<SeededDice>, e: &mut Entry, d6: i32) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let mut c = Ctx { pos: ctx.pos, dice: Fixed(d6, 0), path: Path::EMPTY };
        let flow = start(&mut c, e, &mut fx);
        ctx.pos = c.pos;
        assert_eq!(c.dice.1, 1, "one d6");
        (flow, fx)
    }

    struct Fixed(i32, u64);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    /// `interpret_throw_in_direction_matches_java_d6_table`, `scatter_one_square_directions`:
    /// the square for every base direction and roll.
    #[test]
    fn the_scatter_follows_the_throw_in_table() {
        let c = Coord::new(5, 5);
        let cases = [
            (Coord::new(6, 5), [(1, -1), (1, 0), (1, 1)]),
            (Coord::new(4, 5), [(-1, 1), (-1, 0), (-1, -1)]),
            (Coord::new(5, 6), [(1, 1), (0, 1), (-1, 1)]),
            (Coord::new(5, 4), [(-1, -1), (0, -1), (1, -1)]),
        ];
        for (to, want) in cases {
            for roll in 1..=6 {
                let side = [0, 0, 1, 1, 2, 2][roll as usize - 1];
                assert_eq!(scatter_delta(c, to, roll), want[side], "{to:?} {roll}");
            }
        }
    }

    /// `in_bounds_scatter_produces_coordinate_to_param`, `the_scatter_square_becomes_a_move_square`:
    /// an empty square: COORDINATE_TO and the move square, the next step.
    #[test]
    fn an_empty_square_publishes_the_coordinate() {
        let mut ctx = game(&[SkillId::BallAndChain]);
        let mut e = with_step(Coord::new(5, 5), Coord::new(6, 5));
        let (flow, fx) = scatter(&mut ctx, &mut e, 3);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::CoordinateTo, v: Coord::new(6, 5).pack() as i32 }));
        assert_eq!(fx.published(1), None);
        assert_eq!(ctx.pos.move_squares.get(Coord::new(6, 5)), Some(MoveSq { c: Coord::new(6, 5), dodge: 0, gfi: 0 }));
        assert_eq!(Coord::unpack(e.p[COORDINATE_TO]), Coord::new(6, 5));
        // Square (0, 0) that came as a parameter is a square.
        let mut e = with_step(Coord::new(0, 0), Coord::new(0, 1));
        assert_eq!(scatter(&mut ctx, &mut e, 3).0, Flow::Next);
    }

    /// On a player: the move counts, BLOCK_DEFENDER_ID after COORDINATE_TO, the end label.
    #[test]
    fn a_player_on_the_square_is_blocked() {
        let mut ctx = game(&[SkillId::BallAndChain]);
        ctx.pos.board.set_coord(30, Coord::new(6, 6));
        ctx.pos.board.set_state(30, crate::pstate::PState(crate::pstate::STANDING));
        let mut e = with_step(Coord::new(5, 5), Coord::new(6, 5));
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_MOVING as i32 });
        let (flow, fx) = scatter(&mut ctx, &mut e, 6);
        assert_eq!(flow, Flow::Goto(Label::END_MOVING));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::BlockDefenderId, v: 30 }));
        assert_eq!(ctx.pos.acting.current_move, 1);
    }

    /// `off_pitch_scatter_keeps_its_scatter_event`,
    /// `a_ball_and_chain_player_into_the_crowd_ends_the_turn_from_the_switch_on`: into the crowd
    /// INJURY_TYPE crowd push, END_TURN for a player of the playing team only, no COORDINATE_TO,
    /// the fall-down label.
    #[test]
    fn a_scatter_off_the_pitch_falls_into_the_crowd() {
        for home_playing in [true, false] {
            let mut ctx = game(&[SkillId::BallAndChain]);
            ctx.pos.g.home_playing = home_playing;
            let mut e = with_step(Coord::new(0, 5), Coord::new(-1, 5));
            set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFallDown, v: Label::FALL_DOWN as i32 });
            let (flow, fx) = scatter(&mut ctx, &mut e, 3);
            assert_eq!(flow, Flow::Goto(Label::FALL_DOWN));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::InjuryTypeName, v: crate::injury::fall::CROWD_PUSH }));
            let end = home_playing == crate::board::is_home_slot(P);
            assert_eq!(fx.published(1), end.then_some(Param { key: ParamKey::EndTurn, v: 1 }));
            assert_eq!(fx.published(2), None);
        }
    }

    /// `set_parameter_coordinate_to_sets_both`: COORDINATE_TO is also the original target; a
    /// real re-roll setting cannot be held.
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
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::BallAndChainRrSetting, v: 2 }));
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
