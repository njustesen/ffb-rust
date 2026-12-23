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

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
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

/// `side_stepping`: [`answer_word`].
pub const SIDE_STEP: usize = 2;
/// `standing_firm`: [`answer_word`].
pub const STAND_FIRM: usize = 3;

/// `Entry::phase`: this machine made the side step itself (the wait for the side-stepper's
/// square has no starting square; see `command`).
pub const PH_SIDE_STEPPED: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::new("startingPushbackSquare", STARTING_SQUARE, FieldKind::PushbackSquare, 0),
    Field::new("usingSideStep", SIDE_STEP, FieldKind::PlayerAnswer, 0),
    Field::new("usingStandFirm", STAND_FIRM, FieldKind::PlayerAnswer, 0),
];
pub const UNSET: &[&str] = &["usingGrab"];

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

/// An answer map of the step (`usingStandFirm`, `usingSideStep`) as a payload word: 0 = empty,
/// else the one player it holds as slot + 1 with his answer in bit 7.
pub const fn answer_word(player: Slot, answer: bool) -> i16 {
    (player as i16 + 1) | (answer as i16) << 7
}

/// The answer an [`answer_word`] holds for `player`. `Err`: the map holds another player.
fn answer_of(word: i16, player: Slot) -> Result<Option<bool>, ()> {
    if word == 0 {
        Ok(None)
    } else if word & 0x7f == player as i16 + 1 {
        Ok(Some(word & 0x80 != 0))
    } else {
        Err(())
    }
}

/// `PlayerAction::is_blitzing`.
fn is_blitzing(a: Option<PlayerAction>) -> bool {
    matches!(
        a,
        Some(
            PlayerAction::Blitz
                | PlayerAction::BlitzSelect
                | PlayerAction::BlitzMove
                | PlayerAction::PutridRegurgitationMove
                | PlayerAction::KickEmBlitz
        )
    )
}

/// What `execute_step` comes to with an empty stack of pushes and a starting square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Unported,
    /// The Stand Firm question is open.
    AskStandFirm,
    /// The Side Step question is open.
    AskSideStep,
    /// The defender stands firm: no push.
    StandsFirm,
    /// The defender side-steps: the step waits for his square without a starting square.
    SideSteps,
    /// The step waits for the coach's square behind the defender.
    Regular,
}

/// The hooks of `execute_step` (Stand Firm, priority 2; Side Step, priority 4) for the first
/// push of the game's defender. The answer maps are updated as the hooks update them.
fn hooks(pos: &Position, e: &mut Entry) -> Outcome {
    let word = e.p[STARTING_SQUARE];
    if word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0 {
        return Outcome::Unported;
    }
    let (square, dir) = square_of(word);
    let defender = pushed(pos, square);
    let attacker = pos.acting.slot;
    if defender == NO_SLOT || defender != pos.g.defender || attacker == NO_SLOT {
        return Outcome::Unported;
    }
    let d = &pos.players[defender as usize];
    let a = &pos.players[attacker as usize];
    let state = pos.board.state(defender);
    // Take Root, Monstrous Mouth, Eye Gouge and Grab are not held.
    if state.is_some_and(|s| s.is_rooted() || s.is_chomped())
        || a.has_skill(SkillId::Grab)
        || a.has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE)
        || a.has_prop(prop::CANCELS_CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE)
        || a.has_skill(SkillId::EyeGouge)
        || a.has_prop(prop::CAN_REMOVE_OPPONENT_ASSISTS)
    {
        return Outcome::Unported;
    }
    // Stand Firm asks for the skill, Side Step for the property; a player with one and not
    // the other is not held.
    let stand_firm = d.has_skill(SkillId::StandFirm);
    let side_step = d.has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE);
    if stand_firm != d.has_prop(prop::CAN_REFUSE_TO_BE_PUSHED)
        || side_step != (d.has_skill(SkillId::Sidestep) || d.has_skill(SkillId::SideStep))
    {
        return Outcome::Unported;
    }
    let (Ok(mut firm), Ok(side)) = (answer_of(e.p[STAND_FIRM], defender), answer_of(e.p[SIDE_STEP], defender)) else {
        return Outcome::Unported;
    };
    // `old_defender_state.has_tacklezones()` (the stack of pushes is empty); a step without
    // the old state counts as "has tackle zones" in the engine, and the word 0 cannot tell.
    if (stand_firm || side_step) && e.p[OLD_DEFENDER_STATE] == 0 {
        return Outcome::Unported;
    }
    let old_tacklezones = crate::pstate::PState(e.p[OLD_DEFENDER_STATE] as u16 as u32).has_tacklezones();
    if stand_firm {
        if !old_tacklezones
            || (a.has_prop(prop::CANCELS_CAN_REFUSE_TO_BE_PUSHED)
                && is_blitzing(pos.acting.action)
                && is_home_slot(attacker) != is_home_slot(defender))
        {
            firm = Some(false);
            e.p[STAND_FIRM] = answer_word(defender, false);
        }
        match firm {
            None => return Outcome::AskStandFirm,
            Some(true) => return Outcome::StandsFirm,
            Some(false) => {}
        }
    }
    if side_step && side.unwrap_or(true) && old_tacklezones {
        // `free_square_around_defender`.
        let free = square.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT);
        if free {
            return match side {
                None => Outcome::AskSideStep,
                _ => Outcome::SideSteps,
            };
        }
    }
    if !has_free_square(pos, square, dir) {
        return Outcome::Unported;
    }
    Outcome::Regular
}

/// `execute_step` with an empty stack of pushes.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let before = *e;
    match hooks(&ctx.pos, e) {
        Outcome::Unported => {
            *e = before;
            Flow::Unported
        }
        Outcome::AskStandFirm | Outcome::AskSideStep | Outcome::Regular => Flow::Continue,
        Outcome::StandsFirm => {
            // No push: the squares go, the hook's parameters, then the step's two.
            e.p[STARTING_SQUARE] = 0;
            fx.publish(ParamKey::FollowupChoice, 0);
            fx.publish(ParamKey::BallKnockedLoose, 0);
            fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
            fx.publish(ParamKey::DefenderPushed, 1);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            Flow::Next
        }
        Outcome::SideSteps => {
            // The squares around the defender are his team's choice; the starting square goes.
            e.p[STARTING_SQUARE] = 0;
            e.phase |= PH_SIDE_STEPPED;
            Flow::Continue
        }
    }
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: the answer to the open skill question, or CLIENT_PUSHBACK; then
/// `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::USE_SKILL {
        // The answer is filed against the player the open question named (the engine keeps
        // that question outside its JSON; the hooks, run again on the same state, name it).
        let mut probe = *e;
        let defender = ctx.pos.g.defender;
        match hooks(&ctx.pos, &mut probe) {
            Outcome::AskStandFirm => e.p[STAND_FIRM] = answer_word(defender, a.a != 0),
            Outcome::AskSideStep => e.p[SIDE_STEP] = answer_word(defender, a.a != 0),
            // No question is open: the engine runs the step again on an answer it does not
            // file. Not held.
            _ => return Flow::Unported,
        }
        return execute(ctx, e, fx);
    }
    if a.kind != act::PUSH_TO {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    let word = e.p[STARTING_SQUARE];
    // After a side step the step holds no starting square; the pushed player is the game's
    // defender. Only a wait this machine came to itself is taken (the engine's stack of
    // pushes, which a chain push fills, is not in its JSON).
    let side_stepped = word == 0
        && e.phase & PH_SIDE_STEPPED != 0
        && pos.g.defender != NO_SLOT
        && e.p[SIDE_STEP] == answer_word(pos.g.defender, true);
    if !side_stepped && (word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0) {
        return Flow::Unported;
    }
    let player = if side_stepped { pos.g.defender } else { pushed(pos, square_of(word).0) };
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
        for (slot, id) in [(ATT, SkillId::Grab), (ATT, SkillId::EyeGouge)] {
            let mut c = game();
            with_skill(&mut c, slot, id);
            assert_eq!(wait(&mut c, &mut step()), Flow::Unported, "{id:?}");
        }
        // A skill answer with no question open; a push after a side step this machine did
        // not make itself.
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Unported);
        let mut e = step();
        e.p[STARTING_SQUARE] = 0;
        e.p[SIDE_STEP] = answer_word(DEF, true);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Unported);
        // A defender with a skill question and no old state.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = 0;
        assert_eq!(wait(&mut c, &mut e), Flow::Unported);
    }

    fn with_skill(c: &mut Ctx<SeededDice>, slot: Slot, id: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[slot as usize].set_skills(skills);
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, yes: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, yes as i16, 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// stand_firm_behaviour.rs: `stand_firm_not_decided_parks_the_offer`,
    /// `stand_firm_accepted_cancels_push`, `stand_firm_declined_returns_false`,
    /// `stand_firm_with_no_tacklezone_auto_declines`; the Juggernaut blitz.
    #[test]
    fn stand_firm_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: no push, the follow-up is called off, the defender stays.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::BallKnockedLoose, 0),
                (ParamKey::CatchScatterThrowInModeCleared, 0),
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
            ]
        );
        assert_eq!((e.p[STAND_FIRM], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 5));
        // Declined: the regular wait, then the push.
        let mut e = step();
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: declined without a question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        // A blitzing Juggernaut cancels it; a blocking one does not.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        with_skill(&mut c, ATT, SkillId::Juggernaut);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], 0);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
    }

    /// sidestep_behaviour.rs: `an_undecided_sidestep_asks_instead_of_deciding`,
    /// `side_step_accepted_clears_starting_square`, `side_step_declined_in_map_returns_false`,
    /// `side_step_with_no_free_square_returns_false`.
    #[test]
    fn side_step_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: the step waits without a starting square; any free square takes the push.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 4));
        assert_eq!(out[0], (ParamKey::DefenderPushed, 1));
        // Declined: the regular wait.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let (flow, _) = answer(&mut c, &mut e, false);
        assert_eq!(flow, Flow::Continue);
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, false), step().p[STARTING_SQUARE]));
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: no question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Unported);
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
