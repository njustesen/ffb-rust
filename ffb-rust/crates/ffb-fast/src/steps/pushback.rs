//! bb2025 `StepPushback`: `ffb-engine/src/step/bb2025/block/step_pushback.rs`, with
//! `UtilServerPushback` (`util/util_server_pushback.rs`) and the conditions of its six hooks
//! (`skill_behaviour/bb2025/{take_root,stand_firm,grab,sidestep,monstrous_mouth,eye_gouge}_
//! behaviour.rs`).
//!
//! Ported: the first push of the block's defender to a free square. `start` finds the three
//! squares behind the defender and waits for the coach when one of them is free and no hook
//! acts; the push command moves the defender (a ball at rest on his square goes along) and
//! publishes DEFENDER_PUSHED, STARTING_PUSHBACK_SQUARE (none), for a push onto a moving ball
//! CATCH_SCATTER_THROW_IN_MODE (scatter) and PUSHED_ON_BALL, then PLAYER_ENTERING_SQUARE and
//! PLAYER_WAS_PUSHED.
//!
//! Unported:
//! - `start` without a starting square (the engine waits without a question), or with a locked
//!   one (a chain push is under way: the stack of pushes is not in the engine's JSON);
//! - a player on the starting square who is not the game's defender (chain push, or two
//!   players on one square);
//! - no free square behind the defender: a chain push or a push into the crowd (an injury);
//! - a hook that acts or asks: a rooted or chomped defender; a defender with Stand Firm
//!   (`canRefuseToBePushed`) or Side Step (`canChooseOwnPushedBackSquare`); an attacker with
//!   Grab (`canPushBackToAnySquare`) or Eye Gouge (`canRemoveOpponentAssists`);
//! - a push command onto an occupied square (the chain push starts).
//!
//! Not carried: the pushback squares of the field model. The engine marks the chosen one and
//! clears them all when the push is made; nothing else reads them on the ported path. The
//! command needs none of the hook conditions: with a push on the stack and a free square the
//! engine pushes at once.
//!
//! Payload: the old defender state (`PlayerState` id) and the starting square as one word
//! ([`square_word`], 0 = none). `grabbing` and the two answer maps are only set on unported
//! paths.

use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::steps::init_feeding::SCATTER_BALL;
use crate::geom::{Coord, Dir};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// [`square_word`], 0 = none.
pub const STARTING_SQUARE: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::new("startingPushbackSquare", STARTING_SQUARE, FieldKind::PushbackSquare, 0),
];
pub const UNSET: &[&str] = &["usingGrab", "usingSideStep", "usingStandFirm"];

/// `Direction::name`, in the engine's order.
pub const DIR_NAMES: [&str; 8] = ["North", "Northeast", "East", "Southeast", "South", "Southwest", "West", "Northwest"];

/// `Direction`, in the engine's order.
pub const DIRS: [Dir; 8] = [Dir::North, Dir::Northeast, Dir::East, Dir::Southeast, Dir::South, Dir::Southwest, Dir::West, Dir::Northwest];

const SQ_HOME_CHOICE: i16 = 1 << 12;
const SQ_SELECTED: i16 = 1 << 13;
const SQ_LOCKED: i16 = 1 << 14;

/// A `PushbackSquare` as a payload word and parameter value: x (bits 0-4), y (5-8), the
/// direction (9-11), `home_choice`, `selected`, `locked`, all plus one; 0 is "no square". The
/// square is on the pitch.
pub const fn square_word(c: Coord, dir: Dir, home_choice: bool, selected: bool, locked: bool) -> i16 {
    let mut w = c.x as i16 | (c.y as i16) << 5 | (dir as i16) << 9;
    if home_choice {
        w |= SQ_HOME_CHOICE;
    }
    if selected {
        w |= SQ_SELECTED;
    }
    if locked {
        w |= SQ_LOCKED;
    }
    w + 1
}

/// The square and direction of a [`square_word`] that is not 0.
pub const fn square_of(word: i16) -> (Coord, Dir) {
    let w = word - 1;
    (Coord::new((w & 31) as i8, ((w >> 5) & 15) as i8), DIRS[((w >> 9) & 7) as usize])
}

/// `find_pushback_squares_standard`: is one of the three squares behind `from` (seen along
/// `dir`) on the pitch and free?
pub fn has_free_square(pos: &Position, from: Coord, dir: Dir) -> bool {
    let d = dir as usize;
    [DIRS[(d + 7) % 8], dir, DIRS[(d + 1) % 8]].iter().any(|side| {
        let c = from.step(*side, 1);
        c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT
    })
}

/// The player the step pushes (`state.defender`): the one on the starting square, else the
/// game's defender.
fn pushed(pos: &Position, square: Coord) -> Slot {
    let on_square = pos.board.player_at(square);
    if on_square == NO_SLOT {
        pos.g.defender
    } else {
        on_square
    }
}

/// `start` (`execute_step` with an empty stack of pushes).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let word = e.p[STARTING_SQUARE];
    if word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0 {
        return Flow::Unported;
    }
    let (square, dir) = square_of(word);
    let defender = pushed(pos, square);
    let attacker = pos.acting.slot;
    if defender == NO_SLOT || defender != pos.g.defender || attacker == NO_SLOT {
        return Flow::Unported;
    }
    // The hooks.
    let d = &pos.players[defender as usize];
    let a = &pos.players[attacker as usize];
    let state = pos.board.state(defender);
    if state.is_some_and(|s| s.is_rooted() || s.is_chomped())
        || d.has_skill(SkillId::StandFirm)
        || d.has_prop(prop::CAN_REFUSE_TO_BE_PUSHED)
        || d.has_skill(SkillId::Sidestep)
        || d.has_skill(SkillId::SideStep)
        || d.has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE)
        || a.has_skill(SkillId::Grab)
        || a.has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE)
        || a.has_skill(SkillId::EyeGouge)
        || a.has_prop(prop::CAN_REMOVE_OPPONENT_ASSISTS)
    {
        return Flow::Unported;
    }
    if !has_free_square(pos, square, dir) {
        return Flow::Unported;
    }
    Flow::Continue
}

/// `handle_command`: CLIENT_PUSHBACK, then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::PUSH_TO {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    let word = e.p[STARTING_SQUARE];
    if word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0 {
        return Flow::Unported;
    }
    let player = pushed(pos, square_of(word).0);
    let to = Coord::unpack(a.a);
    if player == NO_SLOT || player != pos.g.defender || !to.is_on_pitch() || pos.board.player_at(to) != NO_SLOT {
        return Flow::Unported;
    }
    // `push_player`.
    let old = pos.board.coord(player);
    if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
        pos.g.ball = to;
    }
    pos.board.set_coord(player, to);
    if update_move_squares(pos, false).is_err() {
        return Flow::Unported;
    }
    e.p[STARTING_SQUARE] = 0;
    fx.publish(ParamKey::DefenderPushed, 1);
    fx.publish(ParamKey::StartingPushbackSquare, 0);
    if pos.g.ball_moving && pos.g.ball == to {
        fx.publish(ParamKey::CatchScatterThrowInMode, SCATTER_BALL);
        fx.publish(ParamKey::PushedOnBall, 1);
    }
    fx.publish(ParamKey::PlayerEnteringSquare, player as i32);
    fx.publish(ParamKey::PlayerWasPushed, 1);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::StartingPushbackSquare => {
            if p.v < 0 || p.v > i16::MAX as i32 {
                return Recv::Unknown;
            }
            e.p[STARTING_SQUARE] = p.v as i16;
        }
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
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The attacker on (5, 5) pushes the defender on (6, 5) east.
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::Pushback);
        let square = square_word(Coord::new(6, 5), Dir::East, true, false, false);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: square as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 }), Recv::Pass);
        e
    }

    fn place(c: &mut Ctx<SeededDice>, s: Slot, x: i8, y: i8) {
        c.pos.board.set_coord(s, Coord::new(x, y));
        c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    fn wait(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    fn push(c: &mut Ctx<SeededDice>, e: &mut Entry, to: Coord) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::PUSH_TO, to.pack(), 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// util_server_pushback.rs tests: `pushback_east_produces_three_squares`,
    /// `pushback_on_sideline_filters_out_of_bounds`, `pushback_prefers_free_squares_over_
    /// occupied`, `pushback_all_occupied_returns_all_three_for_crowd_push`.
    #[test]
    fn the_three_squares_lie_behind_the_defender() {
        let mut c = game();
        assert!(has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        place(&mut c, 41, 7, 4);
        place(&mut c, 42, 7, 5);
        assert!(has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        place(&mut c, 43, 7, 6);
        assert!(!has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        // Towards the sideline nothing is on the pitch.
        assert!(!has_free_square(&c.pos, Coord::new(6, 0), Dir::North));
        assert!(has_free_square(&c.pos, Coord::new(6, 0), Dir::Northeast));
        // The word keeps the square.
        for (i, dir) in DIRS.iter().enumerate() {
            assert_eq!(*dir as usize, i);
            let w = square_word(Coord::new(25, 14), *dir, true, true, true);
            assert!(w > 0);
            assert_eq!(square_of(w), (Coord::new(25, 14), *dir));
        }
        assert_eq!(square_word(Coord::new(0, 0), Dir::North, false, false, false), 1);
    }

    /// `starting_square_with_free_adjacent_stays_cont`, `no_starting_square_stays_cont` (that
    /// wait is unported).
    #[test]
    fn a_free_square_waits_for_the_coach() {
        let mut c = game();
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        assert_eq!(wait(&mut c, &mut Entry::new(StepId::Pushback)), Flow::Unported);
    }

    /// `push_to_command_with_empty_target_square_publishes_defender_pushed`,
    /// `starting_pushback_square_cleared_after_do_push`.
    #[test]
    fn the_push_moves_the_defender_and_publishes() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = push(&mut c, &mut e, Coord::new(7, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(7, 4));
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(
            out,
            vec![
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
    }

    /// `push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball`; a carried ball goes
    /// along.
    #[test]
    fn the_ball_is_pushed_along_or_scattered() {
        let mut c = game();
        c.pos.g.ball = Coord::new(7, 5);
        c.pos.g.ball_moving = true;
        let (flow, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[2], (ParamKey::CatchScatterThrowInMode, SCATTER_BALL));
        assert_eq!(out[3], (ParamKey::PushedOnBall, 1));
        assert_eq!(out.len(), 6);
        let mut c = game();
        c.pos.g.ball = Coord::new(6, 5);
        let (_, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(c.pos.g.ball, Coord::new(7, 5));
        assert_eq!(out.len(), 4);
    }

    /// The chain push, the crowd push and the hooks are unported and change nothing.
    #[test]
    fn the_unported_branches_change_nothing() {
        // A push onto an occupied square.
        let mut c = game();
        place(&mut c, 41, 7, 5);
        let mut e = step();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Unported, vec![]));
        assert_eq!((c.pos.board.coord(DEF), e), (Coord::new(6, 5), step()));
        // No free square.
        place(&mut c, 42, 7, 4);
        place(&mut c, 43, 7, 6);
        assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        // A locked starting square: a chain push under way.
        let mut c = game();
        let mut e = step();
        e.p[STARTING_SQUARE] = square_word(Coord::new(6, 5), Dir::East, true, true, true);
        assert_eq!(wait(&mut c, &mut e), Flow::Unported);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Unported);
        // Another player on the starting square.
        let mut c = game();
        c.pos.g.defender = 41;
        assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        assert_eq!(push(&mut c, &mut step(), Coord::new(7, 5)).0, Flow::Unported);
        // The hooks.
        let mut c = game();
        c.pos.board.set_state(DEF, PState(STANDING | BIT_ROOTED));
        assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        for (slot, id) in [(DEF, SkillId::StandFirm), (DEF, SkillId::Sidestep), (ATT, SkillId::Grab), (ATT, SkillId::EyeGouge)] {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(id);
            c.pos.players[slot as usize].set_skills(skills);
            assert_eq!(wait(&mut c, &mut step()), Flow::Unported, "{id:?}");
        }
    }

    /// `set_parameter_old_defender_state_accepted`, `set_parameter_starting_pushback_square_
    /// accepted`, `set_parameter_unrecognised_returns_false`.
    #[test]
    fn the_parameters_are_stored() {
        let e = step();
        assert_eq!(e.p[..2], [(STANDING | BIT_ACTIVE) as i16, square_word(Coord::new(6, 5), Dir::East, true, false, false)]);
        let mut e = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, step());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: 0 }), Recv::Pass);
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: -1 }), Recv::Unknown);
    }
}
