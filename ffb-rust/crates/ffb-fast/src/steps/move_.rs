//! bb2025 `StepMove`: `ffb-engine/src/step/bb2025/move_/step_move.rs`.
//!
//! Ported in full: the acting player takes the square COORDINATE_TO, the move counter grows
//! (by two for a jump), a once-only extra rush is marked used when the move goes past the free
//! rushes, the ball goes along with its carrier, the rush mark of the next square is set, the
//! move squares are recomputed after the last square of the path, and PLAYER_ENTERING_SQUARE
//! is published.
//!
//! Left out (no state a rule reads): the track number, the dice decorations, the sound, the
//! `PlayerMoved` event. The rushing statistic is a record for the host carry (F17.2 W2).
//!
//! Payload: COORDINATE_FROM, COORDINATE_TO, the size of the rest of the move stack. `phase`
//! bit 0: COORDINATE_TO was written by a parameter. A new entry's payload is all zero and
//! zero is "no coordinate" (the engine step's default); square (0, 0), whose packed word is
//! zero too, is told apart by the bit. A stack loaded through `FIELDS` has no bit: there a
//! COORDINATE_TO of square (0, 0) reads as "none" (see the report of this port).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_next_move_going_for_it, update_move_squares};
use crate::props::{prop, skill_props, SKILLS_USAGE_REGULAR};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, SkillSet};
use crate::steps::{Field, FieldKind};

pub const COORDINATE_FROM: usize = 0;
pub const COORDINATE_TO: usize = 1;
pub const MOVE_STACK_SIZE: usize = 2;
/// `Entry::phase` bit: COORDINATE_TO arrived as a parameter.
pub const PH_TO_WRITTEN: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::new("coordinateFrom", COORDINATE_FROM, FieldKind::Coord, 0),
    Field::new("coordinateTo", COORDINATE_TO, FieldKind::Coord, 0).written(PH_TO_WRITTEN),
    Field::new("moveStackSize", MOVE_STACK_SIZE, FieldKind::Int, 0),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if pos.board.state(slot).is_some_and(|s| s.is_pinned()) {
        return Flow::Next;
    }
    // `coordinate_to == None`: a zero word nobody wrote (a new entry), or the packed "none".
    let word = e.p[COORDINATE_TO];
    if word == Coord::NONE.pack() || (word == 0 && e.phase & PH_TO_WRITTEN == 0) {
        return Flow::Next;
    }
    let to = Coord::unpack(word);

    let jumping = pos.acting.flag(ap::JUMPING);
    pos.acting.current_move += if jumping { 2 } else { 1 };

    // The once-only extra rush (`skill_id_with_property(CAN_MAKE_AN_EXTRA_GFI_ONCE)`).
    let p = &pos.players[slot as usize];
    let mut once_skill = None;
    let mut once_skills = 0;
    // No skill has the property unless the player's property set does.
    if p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
        for s in SkillId::ALL {
            if p.has_skill(s) && skill_props(s).has(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
                once_skill = Some(s);
                once_skills += 1;
            }
        }
    }
    if let Some(skill) = once_skill {
        let possible_free_rushes = 2 + p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI) as i16;
        if pos.acting.current_move > pos.ma(slot) as i16 + possible_free_rushes {
            // (m37, class a) The engine marks the first one in the player's own skill order,
            // which is not held; two such skills on one player (bb2025: none has the property
            // but Burst of Speed's editions, never both on a player) are a debug assertion, as
            // in `reroll::only_skill_with`.
            let several = once_skills > 1;
            #[cfg(not(test))]
            debug_assert!(!several, "Move: two skills with canMakeAnExtraGfiOnce");
            if several {
                return Flow::Unported;
            }
            // `mark_skill_used`: the activation's set, and the player's when the skill is
            // tracked outside the activation.
            pos.acting.used_skills.insert(skill);
            if !SkillSet(SKILLS_USAGE_REGULAR).has(skill) {
                pos.used[slot as usize].insert(skill);
            }
            // `ReportSkillUse(acting, skill, true, RUSH_ADDITIONAL_SQUARE_ONCE)`.
            if D::RECORDS {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot, skill, used: true, use_: su::RUSH_ADDITIONAL_SQUARE_ONCE, null_skill: false });
            }
        }
    }
    let pos = &mut ctx.pos;

    // `updatePlayerAndBallPosition`: a ball that is not moving on the player's square goes along.
    let old = pos.board.coord(slot);
    let ball_position_updated = !pos.g.ball_moving && old.is_some() && old == pos.g.ball;
    if ball_position_updated {
        pos.g.ball = to;
        // (F17.2 W2) The carrier's `playerResult.rushing += delta_x` (towards the playing
        // team's end zone), for the host carry.
        if D::RECORDS {
            use crate::report::{stat, Rep, Res};
            let dx = if pos.g.home_playing { to.x - old.x } else { old.x - to.x };
            ctx.dice.report(Rep::Res(Res::Add { slot, stat: stat::RUSHING, n: dx as i16 }));
        }
    }
    pos.board.set_coord(slot, to);
    let rush = is_next_move_going_for_it(pos);
    pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    // (m37) `update_move_squares` refuses nothing.
    if e.p[MOVE_STACK_SIZE] == 0 {
        let _ = update_move_squares(pos, false);
    }
    fx.publish(ParamKey::PlayerEnteringSquare, slot as i32);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::CoordinateFrom => e.p[COORDINATE_FROM] = p.v as i16,
        ParamKey::CoordinateTo => {
            e.p[COORDINATE_TO] = p.v as i16;
            e.phase |= PH_TO_WRITTEN;
        }
        // The length of the path.
        ParamKey::MoveStack => e.p[MOVE_STACK_SIZE] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::rules::Action;
    use crate::state::{PlayerData, Position};

    const P: u8 = 3;

    /// A home MA 6 player, active and MOVING on (5, 5), on a MOVE.
    fn mover(skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[P as usize] = PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY);
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(MOVING | BIT_ACTIVE));
        pos.acting.slot = P;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    /// A Move entry that received COORDINATE_FROM (5, 5), COORDINATE_TO and the stack size.
    fn entry(to: Coord, rest: i32) -> Entry {
        let mut e = Entry::new(StepId::Move);
        for (key, v) in [
            (ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32),
            (ParamKey::CoordinateTo, to.pack() as i32),
            (ParamKey::MoveStack, rest),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        start(ctx, e, &mut Box::new(Fx::new()))
    }

    /// step_move.rs `no_acting_player_returns_next_step`.
    #[test]
    fn no_acting_player_is_the_next_step() {
        let mut ctx = mover(&[]);
        ctx.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(6, 5), 0)), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(5, 5));
    }

    /// step_move.rs `moves_player_to_coordinate_to`, `increments_current_move_by_one_for_non_jumping`.
    #[test]
    fn the_player_takes_the_square_and_the_move_counter_grows() {
        let mut ctx = mover(&[]);
        ctx.pos.acting.current_move = 2;
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(6, 5), 0)), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(6, 5));
        assert_eq!(ctx.pos.board.player_at(Coord::new(6, 5)), P);
        assert_eq!(ctx.pos.board.player_at(Coord::new(5, 5)), NO_SLOT);
        assert_eq!(ctx.pos.acting.current_move, 3);
        assert!(!ctx.pos.acting.flag(ap::GOES_FOR_IT));
        ctx.pos.board.check().unwrap();
    }

    /// step_move.rs `increments_current_move_by_two_for_jumping`.
    #[test]
    fn a_jump_costs_two() {
        let mut ctx = mover(&[]);
        ctx.pos.acting.current_move = 2;
        ctx.pos.acting.set_flag(ap::JUMPING, true);
        // The rest of the path is not empty: the move squares are not recomputed.
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(7, 5), 1)), Flow::Next);
        assert_eq!(ctx.pos.acting.current_move, 4);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(7, 5));
    }

    /// step_move.rs `rooted_player_does_not_move`.
    #[test]
    fn a_rooted_player_does_not_move() {
        let mut ctx = mover(&[]);
        ctx.pos.board.set_state(P, PState(STANDING | BIT_ACTIVE | BIT_ROOTED));
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(6, 5), 0)), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(5, 5));
        assert_eq!(ctx.pos.acting.current_move, 0);
    }

    /// step_move.rs `no_coordinate_to_returns_next_step`.
    #[test]
    fn without_a_target_nothing_moves() {
        let mut ctx = mover(&[]);
        let mut e = Entry::new(StepId::Move).with(COORDINATE_TO, Coord::NONE.pack());
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(5, 5));
        assert_eq!(ctx.pos.acting.current_move, 0);
        // A new entry that never got the parameter has none either.
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::Move)), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(5, 5));
        // Square (0, 0) that came as a parameter is a square.
        ctx.pos.board.set_coord(P, Coord::new(1, 1));
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(0, 0), 0)), Flow::Next);
        assert_eq!(ctx.pos.board.coord(P), Coord::new(0, 0));
    }

    /// step_move.rs `ball_moves_with_carrier`, and a ball that is moving or lies elsewhere
    /// stays.
    #[test]
    fn the_ball_goes_with_its_carrier() {
        let mut ctx = mover(&[]);
        ctx.pos.g.ball = Coord::new(5, 5);
        run(&mut ctx, &mut entry(Coord::new(6, 5), 0));
        assert_eq!(ctx.pos.g.ball, Coord::new(6, 5));
        let mut ctx = mover(&[]);
        ctx.pos.g.ball = Coord::new(5, 5);
        ctx.pos.g.ball_moving = true;
        run(&mut ctx, &mut entry(Coord::new(6, 5), 0));
        assert_eq!(ctx.pos.g.ball, Coord::new(5, 5));
        let mut ctx = mover(&[]);
        ctx.pos.g.ball = Coord::new(10, 10);
        run(&mut ctx, &mut entry(Coord::new(6, 5), 0));
        assert_eq!(ctx.pos.g.ball, Coord::new(10, 10));
    }

    /// The square after the last of the movement allowance is a rush; the move squares are
    /// recomputed only after the last square of the path.
    #[test]
    fn the_rush_mark_and_the_move_squares_follow_the_step() {
        let mut ctx = mover(&[]);
        ctx.pos.acting.current_move = 5;
        run(&mut ctx, &mut entry(Coord::new(6, 5), 0));
        assert!(ctx.pos.acting.flag(ap::GOES_FOR_IT));
        // Eight free squares around (6, 5), each a rush on 2+.
        let squares = ctx.pos.move_squares.as_slice();
        assert_eq!(squares.len(), 8);
        assert!(squares.iter().all(|m| m.gfi == 2 && m.dodge == 0));
        assert!(ctx.pos.move_squares.get(Coord::new(7, 5)).is_some());

        let mut ctx = mover(&[]);
        run(&mut ctx, &mut entry(Coord::new(6, 5), 2));
        assert!(ctx.pos.move_squares.as_slice().is_empty());
    }

    /// step_move.rs `extra_gfi_once_skill_used_adds_skill_use_report` /
    /// `extra_gfi_once_not_triggered_within_free_rushes`: Burst of Speed is used by the square
    /// past MA + 2.
    #[test]
    fn the_once_only_rush_is_marked_used_past_the_free_rushes() {
        let mut ctx = mover(&[SkillId::BurstOfSpeed]);
        ctx.pos.acting.current_move = 8;
        ctx.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(6, 5), 0)), Flow::Next);
        assert!(ctx.pos.acting.used_skills.has(SkillId::BurstOfSpeed));
        assert_eq!(
            ctx.pos.used[P as usize].has(SkillId::BurstOfSpeed),
            !SkillSet(SKILLS_USAGE_REGULAR).has(SkillId::BurstOfSpeed)
        );

        let mut ctx = mover(&[SkillId::BurstOfSpeed]);
        ctx.pos.acting.current_move = 7;
        ctx.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        assert_eq!(run(&mut ctx, &mut entry(Coord::new(6, 5), 0)), Flow::Next);
        assert!(ctx.pos.acting.used_skills.is_empty());
        assert!(ctx.pos.used[P as usize].is_empty());
    }

    /// PLAYER_ENTERING_SQUARE reaches the steps below.
    struct T;

    impl Steps for T {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;
        fn ported(_: StepId) -> bool {
            true
        }
        fn start(ctx: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::Move => start(ctx, e, fx),
                _ => Flow::Continue,
            }
        }
        fn command(_: &mut Self::Ctx, _: &mut Entry, _: &Action, _: &mut Fx) -> Flow {
            Flow::Continue
        }
        fn set_param(_: &mut Self::Ctx, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::Move {
                return set_param(e, p);
            }
            if p.key == ParamKey::PlayerEnteringSquare {
                e.p[0] = p.v as i16;
            }
            e.p[1] += 1;
            Recv::Pass
        }
        fn on_push(_: &mut Self::Ctx, _: &[Entry]) {}
        fn finished(_: &Self::Ctx) -> bool {
            false
        }
    }

    /// step_move.rs `publishes_player_entering_square`.
    #[test]
    fn the_entered_square_is_published() {
        let mut ctx = mover(&[]);
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[entry(Coord::new(6, 5), 0), Entry::new(StepId::NoOp).with(0, -7)]));
        assert_eq!(m.run::<T>(&mut ctx, &mut Box::new(Fx::new())), Halt::Decision);
        let got = m.current().unwrap();
        assert_eq!((got.step, got.p[0], got.p[1]), (StepId::NoOp, P as i16, 1));
    }

    /// `set_parameter`: COORDINATE_FROM, COORDINATE_TO and the size of MOVE_STACK.
    #[test]
    fn the_parameters_are_stored() {
        let e = entry(Coord::new(6, 5), 3);
        assert_eq!(Coord::unpack(e.p[COORDINATE_FROM]), Coord::new(5, 5));
        assert_eq!(Coord::unpack(e.p[COORDINATE_TO]), Coord::new(6, 5));
        assert_eq!(e.p[MOVE_STACK_SIZE], 3);
        let mut other = e;
        assert_eq!(set_param(&mut other, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(other, e);
    }
}
