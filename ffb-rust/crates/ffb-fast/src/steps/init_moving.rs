//! bb2025 `StepInitMoving`: `ffb-engine/src/step/bb2025/move_/step_init_moving.rs`.
//!
//! Ported: `start` / `execute_step` in full (end of turn, end of the action, the gaze victim,
//! the pop of the first path square with the move-square check and the per-action turn flags,
//! the emptied path, the wait), and the commands `Action::Move`, `Action::EndPlayerAction`,
//! `Action::EndTurn`, the throw and hand-over of a MOVE form and `Action::Foul` (12-25),
//! `Action::BlitzMove` and `Action::Block` (12-27: the blitz and the Kick 'em blitz of the
//! Move sequence). Every other command reports itself unported.
//!
//! Payload: the label to go to at the end, whether the step holds a move stack (the squares
//! are `Ctx::path`), the gaze victim ([`NO_PLAYER`] = none; the Move sequence always gives it),
//! end turn, end player action. The ball and chain re-roll setting (a string) is not held.
//! The engine step's `move_stack_emptied` lives for one command only.

use crate::acting::Unported;
use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::geom::{Coord, Path};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{trim_unsafe_move_stack, update_move_squares};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, td};
use crate::steps::{Field, FieldKind, NONE, NO_PLAYER};

pub const GOTO_ON_END: usize = 0;
/// 1 when the step holds a move stack with squares.
pub const MOVE_STACK: usize = 1;
pub const GAZE_VICTIM: usize = 2;
pub const END_TURN: usize = 3;
pub const END_PLAYER_ACTION: usize = 4;
/// `Entry::phase` bit: GAZE_VICTIM_ID arrived as a parameter. A new entry's payload is all
/// zero and zero is "no victim" (the engine step's default); slot 0 is told apart by the bit.
/// A stack loaded through `FIELDS` has no bit: there a victim in slot 0 reads as "none".
pub const PH_VICTIM_WRITTEN: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("moveStack", MOVE_STACK, FieldKind::NonEmpty, 0),
    Field::new("gazeVictimId", GAZE_VICTIM, FieldKind::Player, 0).written(PH_VICTIM_WRITTEN),
    Field::flag("endTurn", END_TURN),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
];
pub const UNSET: &[&str] = &["ballAndChainReRollSetting"];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute_step(ctx, e, fx, None)
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // `BlockCommandValidator::refuses`: a block that names the acting player is not handled
    // (before the Blood Lust discard is taken).
    if a.kind == act::BLOCK && ctx.pos.acting.slot != NO_SLOT && a.a == ctx.pos.acting.slot as i16 {
        return Flow::Continue;
    }
    // `std::mem::take(&mut blood_lust_discards_move_stack)`: whatever the command is.
    let blood_lust_discards_stack = ctx.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK);
    ctx.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, false);
    match a.kind {
        act::MOVE if !a.path.is_empty() => {
            let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
            if blood_lust_discards_stack {
                ctx.path = Path::EMPTY;
                fx.publish(ParamKey::MoveStack, 0);
                return Flow::Goto(label);
            }
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            // A pinned player that has not moved ends its action instead.
            if !pos.acting.flag(ap::HAS_MOVED)
                && slot != NO_SLOT
                && pos.board.state(slot).is_some_and(|ps| ps.is_pinned())
            {
                e.p[END_PLAYER_ACTION] = 1;
                return execute_step(ctx, e, fx, None);
            }
            let move_start = if slot == NO_SLOT { Coord::NONE } else { pos.board.coord(slot) };
            // `take_path`: only while no move stack is held.
            let taken = if e.p[MOVE_STACK] == 0 {
                match trim_unsafe_move_stack(pos, move_start, &a.path, pos.acting.flag(ap::JUMPING)) {
                    Ok(p) => Some(p),
                    Err(Unported(_)) => return Flow::Unported,
                }
            } else {
                None
            };
            let flow = execute_step(ctx, e, fx, taken);
            if flow == Flow::Unported {
                return flow;
            }
            if move_start.is_some() {
                fx.publish(ParamKey::MoveStart, move_start.pack() as i32);
            }
            flow
        }
        // CLIENT_BLITZ_MOVE (12-27): the move stack taken while none is held, then
        // `execute_step` and the move start. (No Blood Lust discard and no pinned check: those
        // belong to CLIENT_MOVE.)
        act::BLITZ_MOVE if !a.path.is_empty() => {
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            let move_start = if slot == NO_SLOT { Coord::NONE } else { pos.board.coord(slot) };
            let taken = if e.p[MOVE_STACK] == 0 {
                match trim_unsafe_move_stack(pos, move_start, &a.path, pos.acting.flag(ap::JUMPING)) {
                    Ok(p) => Some(p),
                    Err(Unported(_)) => return Flow::Unported,
                }
            } else {
                None
            };
            let flow = execute_step(ctx, e, fx, taken);
            if flow == Flow::Unported {
                return flow;
            }
            if move_start.is_some() {
                fx.publish(ParamKey::MoveStart, move_start.pack() as i32);
            }
            flow
        }
        // CLIENT_BLOCK (12-27): a blitzing player that has not blocked (a Putrid Regurgitation
        // blitz always) dispatches BLITZ, KICK_EM_BLITZ for a Kick 'em blitz, with the
        // defender; otherwise `execute_step`.
        act::BLOCK => {
            let pos = &ctx.pos;
            let action = pos.acting.action;
            let putrid = action == Some(PlayerAction::PutridRegurgitationBlitz);
            let blitzing = matches!(action, Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz)) || putrid;
            if blitzing && (!pos.acting.flag(ap::HAS_BLOCKED) || putrid) {
                if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
                    return Flow::Unported;
                }
                let dispatch = if action == Some(PlayerAction::KickEmBlitz) { PlayerAction::KickEmBlitz } else { PlayerAction::Blitz };
                fx.publish(ParamKey::DispatchPlayerAction, dispatch as i32);
                fx.publish(ParamKey::UsingChainsaw, 0);
                fx.publish(ParamKey::BlockDefenderId, a.a as i32);
                return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
            }
            execute_step(ctx, e, fx, None)
        }
        // An empty path falls through to `execute_step`.
        act::MOVE | act::BLITZ_MOVE => execute_step(ctx, e, fx, None),
        act::END_PLAYER_ACTION => {
            let pos = &mut ctx.pos;
            let took_square = pos.acting.flag(ap::TOOK_SQUARE);
            let was_prone = pos.acting.old_state.is_some_and(|st| st.base() == PRONE);
            if !took_square && (pos.acting.flag(ap::STANDING_UP) || was_prone) {
                pos.acting.set_flag(ap::HAS_MOVED, false);
            }
            // `resetStalling()`, but not with a committed target selection.
            if !took_square && !pos.target.is_some_and(|t| t.committed) {
                pos.g.stalling = false;
            }
            e.p[END_PLAYER_ACTION] = 1;
            execute_step(ctx, e, fx, None)
        }
        act::END_TURN => {
            e.p[END_TURN] = 1;
            execute_step(ctx, e, fx, None)
        }
        act::PASS | act::HAND_OFF => throw(ctx, e, a, fx),
        // CLIENT_FOUL: a FOUL_MOVE player who has not fouled dispatches FOUL with the target;
        // otherwise `execute_step`.
        act::FOUL => {
            let pos = &ctx.pos;
            if pos.acting.action == Some(PlayerAction::FoulMove) && !pos.acting.flag(ap::HAS_FOULED) {
                if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
                    return Flow::Unported;
                }
                fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Foul as i32);
                fx.publish(ParamKey::BlockDefenderId, a.a as i32);
                return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
            }
            execute_step(ctx, e, fx, None)
        }
        act::DECLARE_JUMP => {
            // `change_player_action(acting, its action, true)`, then `execute_step`.
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            if slot != NO_SLOT {
                if let Some(action) = pos.acting.action {
                    crate::select::change_player_action_held(pos, &mut ctx.dice, slot, action, true);
                }
            }
            execute_step(ctx, e, fx, None)
        }
        // CLIENT_USE_FUMBLEROOSKIE: a moving action of a player who holds the ball drops it
        // (the ball moves, the mark is pending); then `execute_step` again.
        act::USE_SKILL if a.a != 0 && a.b == crate::enums::SkillId::Fumblerooskie as i16 => {
            fumblerooskie(&mut ctx.pos, &mut ctx.dice);
            execute_step(ctx, e, fx, None)
        }
        _ => Flow::Unported,
    }
}

/// `UseSkill { Fumblerooskie, true }` (InitMoving and InitSelecting): with an action that
/// `allows_fumblerooskie` (a moving one) and the ball held, the ball moves and the mark is
/// pending; otherwise nothing changes.
pub fn fumblerooskie<D: Dice>(pos: &mut crate::state::Position, dice: &mut D) {
    let slot = pos.acting.slot;
    let allows = pos.acting.action.is_some_and(crate::moves::is_moving);
    if allows && slot != NO_SLOT && crate::select::has_ball(pos, slot) {
        pos.g.ball_moving = true;
        // `ReportFumblerooskie(acting, true)`.
        if D::RECORDS {
            dice.report(crate::report::Rep::Fumblerooskie { slot, used: true });
        }
        pos.acting.set_flag(ap::FUMBLEROOSKIE_PENDING, true);
    }
}

/// `Action::Pass { coord }` and `Action::HandOff { receiver_id }`: the throw of a player that
/// declared the MOVE form. The thrower, his action and the pass coordinate are set here (the
/// engine's stand-in for the command StepInitPassing takes), PASS or HAND_OVER is dispatched to
/// the end label and the catcher published. A pass out of range dispatches PASS and sets
/// nothing (`PassRangeService::ignores_client_pass`). Any other declared action (a Hail Mary
/// among them) is unported.
fn throw<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Unported;
    }
    if a.kind == act::HAND_OFF {
        if !matches!(pos.acting.action, Some(PlayerAction::HandOverMove) | Some(PlayerAction::HandOver)) {
            return Flow::Unported;
        }
        if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
            return Flow::Unported;
        }
        let at = pos.board.coord(a.a as u8);
        if at.is_some() {
            pos.g.pass_coordinate = at;
        }
        pos.g.thrower = slot;
        pos.g.thrower_action = Some(PlayerAction::HandOver);
        fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::HandOver as i32);
        fx.publish(ParamKey::CatcherId, a.a as i32);
        return Flow::Goto(label);
    }
    if !matches!(pos.acting.action, Some(PlayerAction::PassMove) | Some(PlayerAction::Pass)) {
        return Flow::Unported;
    }
    let target = Coord::unpack(a.a);
    if !target.is_on_pitch() {
        return Flow::Unported;
    }
    let from = pos.board.coord(slot);
    let in_range = from.is_some() && crate::passing::pass_distance(pos, from, target).is_some();
    fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32);
    if in_range {
        let catcher = pos.board.player_at(target);
        pos.g.pass_coordinate = target;
        pos.g.thrower = slot;
        pos.g.thrower_action = Some(PlayerAction::Pass);
        fx.publish(ParamKey::CatcherId, if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 });
    }
    Flow::Goto(label)
}

/// `execute_step`. `taken` is the path `take_path` stored on this command (`Some(empty)`: the
/// trim emptied it, the engine's `move_stack_emptied`).
fn execute_step<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, taken: Option<Path>) -> Flow {
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    if e.p[END_TURN] != 0 {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CheckForgo, 1);
        return Flow::Goto(label);
    }
    if e.p[END_PLAYER_ACTION] != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    // No victim: the "no player" word, or a zero word nobody wrote (a new entry).
    let victim = e.p[GAZE_VICTIM];
    if victim != NO_PLAYER && (victim != 0 || e.phase & PH_VICTIM_WRITTEN != 0) {
        ctx.pos.acting.action = Some(PlayerAction::Gaze);
        ctx.pos.g.defender = victim as u8;
        return Flow::Next;
    }
    // The step's move stack: the one taken on this command, else the held one.
    let stack = match taken {
        Some(p) => p,
        None if e.p[MOVE_STACK] != 0 => ctx.path,
        None => Path::EMPTY,
    };
    if !stack.is_empty() {
        let pos = &mut ctx.pos;
        let slot = pos.acting.slot;
        let coordinate_to = stack.as_slice()[0];
        let coordinate_from = if slot == NO_SLOT { Coord::NONE } else { pos.board.coord(slot) };
        let coordinate_from = if coordinate_from.is_none() { Coord::new(0, 0) } else { coordinate_from };
        if !coordinate_to.is_on_pitch() {
            // The engine step waits with its own copy of the stack popped and nothing
            // published: its copy now differs from the other steps', which `Ctx::path` cannot
            // show.
            return Flow::Unported;
        }
        let jumping = pos.acting.flag(ap::JUMPING);
        // (m37) `update_move_squares` refuses nothing.
        let _ = update_move_squares(pos, jumping);
        let Some(square) = pos.move_squares.get(coordinate_to) else {
            ctx.path = Path::EMPTY;
            fx.publish(ParamKey::MoveStack, 0);
            return Flow::Goto(label);
        };
        pos.acting.set_flag(ap::DODGING, square.dodge > 0 && !jumping);
        pos.acting.set_flag(ap::GOES_FOR_IT, square.gfi > 0);
        pos.commit_target();
        pos.acting.set_flag(ap::HAS_MOVED, true);
        pos.acting.set_flag(ap::TOOK_SQUARE, true);
        pos.active_turn().set_flag(td::TURN_STARTED, true);
        match pos.acting.action {
            Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz) => pos.set_blitz_used(true),
            Some(PlayerAction::FoulMove) => {
                let allows_extra = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL);
                if !allows_extra {
                    pos.active_turn().set_flag(td::FOUL_USED, true);
                }
            }
            Some(PlayerAction::HandOverMove) => pos.active_turn().set_flag(td::HAND_OVER_USED, true),
            Some(PlayerAction::PassMove) => pos.active_turn().set_flag(td::PASS_USED, true),
            Some(PlayerAction::ThrowTeamMateMove) => pos.active_turn().set_flag(td::TTM_USED, true),
            Some(PlayerAction::KickTeamMateMove) => pos.active_turn().set_flag(td::KTM_USED, true),
            Some(PlayerAction::SecureTheBall) => pos.active_turn().set_flag(td::SECURE_THE_BALL_USED, true),
            Some(PlayerAction::PuntMove) | Some(PlayerAction::Punt) => pos.active_turn().set_flag(td::PUNT_USED, true),
            _ => {}
        }
        pos.g.concession_possible = false;
        let mut rest = stack;
        rest.pop_front();
        ctx.path = rest;
        fx.publish(ParamKey::BallAndChainRrSetting, NONE as i32);
        fx.publish(ParamKey::MoveStack, rest.len() as i32);
        fx.publish(ParamKey::CoordinateFrom, coordinate_from.pack() as i32);
        fx.publish(ParamKey::CoordinateTo, coordinate_to.pack() as i32);
        return Flow::Next;
    }
    // `move_stack_emptied`: the trim emptied the path.
    if taken.is_some() {
        return Flow::Goto(label);
    }
    if ctx.pos.acting.slot == NO_SLOT {
        return Flow::Next;
    }
    // The step waits for the path (the prompt with the legal squares is not state).
    Flow::Continue
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::MoveStack => e.p[MOVE_STACK] = (p.v != 0) as i16,
        ParamKey::GazeVictimId => {
            // "No victim" is the fresh entry's form (word 0, bit clear), as a loaded stack has it.
            if p.v == NO_PLAYER as i32 {
                e.p[GAZE_VICTIM] = 0;
                e.phase &= !PH_VICTIM_WRITTEN;
            } else {
                e.p[GAZE_VICTIM] = p.v as i16;
                e.phase |= PH_VICTIM_WRITTEN;
            }
        }
        ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = p.v as i16,
        // A setting (a string) cannot be held; "none" needs no word.
        ParamKey::BallAndChainRrSetting if p.v != NONE as i32 => return Recv::Unknown,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::{PlayerData, Position, SkillSet};

    const UNSEEN: i16 = -7;

    /// InitMoving over a probe (a NoOp that waits and records what reaches it): word 0
    /// MOVE_STACK, 1 COORDINATE_FROM, 2 COORDINATE_TO, 3 MOVE_START, 4 END_TURN +
    /// 2 * END_PLAYER_ACTION + 4 * CHECK_FORGO, 5 the count of parameters.
    struct T;

    impl Steps for T {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;
        fn ported(_: StepId) -> bool {
            true
        }
        fn start(ctx: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::InitMoving => start(ctx, e, fx),
                _ => Flow::Continue,
            }
        }
        fn command(ctx: &mut Self::Ctx, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::InitMoving => command(ctx, e, a, fx),
                _ => Flow::Continue,
            }
        }
        fn set_param(_: &mut Self::Ctx, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::InitMoving {
                return set_param(e, p);
            }
            e.p[5] += 1;
            match p.key {
                ParamKey::MoveStack => e.p[0] = p.v as i16,
                ParamKey::CoordinateFrom => e.p[1] = p.v as i16,
                ParamKey::CoordinateTo => e.p[2] = p.v as i16,
                ParamKey::MoveStart => e.p[3] = p.v as i16,
                ParamKey::EndTurn => e.p[4] |= 1,
                ParamKey::EndPlayerAction => e.p[4] |= 2,
                ParamKey::CheckForgo => e.p[4] |= 4,
                _ => {}
            }
            Recv::Pass
        }
        fn on_push(_: &mut Self::Ctx, _: &[Entry]) {}
        fn finished(_: &Self::Ctx) -> bool {
            false
        }
    }

    const P: u8 = 3;

    /// A home MA 6 player, active and MOVING on (5, 5), declared `action`.
    fn mover(action: PlayerAction) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.players[P as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(MOVING | BIT_ACTIVE));
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        pos.acting.old_state = Some(PState(STANDING | BIT_ACTIVE));
        pos.g.concession_possible = true;
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        Entry::new(StepId::InitMoving)
            .with(GOTO_ON_END, Label::END_MOVING as i16)
            .with(GAZE_VICTIM, NO_PLAYER)
    }

    fn probe(label: Label) -> Entry {
        let mut e = Entry::labelled(StepId::NoOp, label);
        e.p = [UNSEEN, UNSEEN, UNSEEN, UNSEEN, 0, 0];
        e
    }

    /// The machine with InitMoving waiting over [next probe, END_MOVING probe].
    fn waiting(ctx: &mut Ctx<SeededDice>, e: Entry) -> (Machine<Action>, Box<Fx>) {
        let mut m = Machine::new();
        assert!(m.stack.push_sequence(&[e, probe(Label::None), probe(Label::END_MOVING)]));
        let mut fx = Box::new(Fx::new());
        assert_eq!(m.run::<T>(ctx, &mut fx), Halt::Decision);
        assert_eq!(m.current().unwrap().step, StepId::InitMoving);
        (m, fx)
    }

    fn path(squares: &[(i8, i8)]) -> Action {
        let sq: Vec<Coord> = squares.iter().map(|&(x, y)| Coord::new(x, y)).collect();
        Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&sq).unwrap() }
    }

    /// An empty move stack with an acting player: the step waits; without one: next step.
    #[test]
    fn an_empty_move_stack_waits_for_the_path() {
        let mut ctx = mover(PlayerAction::Move);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut ctx, &mut entry(), &mut fx), Flow::Continue);
        ctx.pos.acting.slot = NO_SLOT;
        assert_eq!(start(&mut ctx, &mut entry(), &mut fx), Flow::Next);
    }

    /// The path command: the first square is popped, COORDINATE_FROM / TO, the rest of the
    /// stack and MOVE_START are published, the player has moved, the turn has started.
    #[test]
    fn a_path_pops_its_first_square_and_publishes_the_step() {
        let mut ctx = mover(PlayerAction::Move);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        assert_eq!(m.apply::<T>(&mut ctx, path(&[(6, 5), (7, 5), (8, 5)]), &mut fx), Halt::Decision);
        let got = m.current().unwrap();
        assert_eq!(got.label, Label::None, "next step, no goto");
        assert_eq!(got.p[0], 2);
        assert_eq!(Coord::unpack(got.p[1]), Coord::new(5, 5));
        assert_eq!(Coord::unpack(got.p[2]), Coord::new(6, 5));
        assert_eq!(Coord::unpack(got.p[3]), Coord::new(5, 5));
        // BALL_AND_CHAIN_RE_ROLL_SETTING, MOVE_STACK, COORDINATE_FROM, COORDINATE_TO, MOVE_START.
        assert_eq!(got.p[5], 5);
        assert_eq!(ctx.path.as_slice(), [Coord::new(7, 5), Coord::new(8, 5)]);
        let a = &ctx.pos.acting;
        assert!(a.flag(ap::HAS_MOVED) && a.flag(ap::TOOK_SQUARE));
        assert!(!a.flag(ap::DODGING) && !a.flag(ap::GOES_FOR_IT));
        assert!(ctx.pos.turn[0].flag(td::TURN_STARTED));
        assert!(!ctx.pos.g.concession_possible);
        // The player itself is moved by StepMove.
        assert_eq!(ctx.pos.board.coord(P), Coord::new(5, 5));
    }

    /// A held move stack (the MOVE_STACK the sequence was built with) is popped at `start`.
    #[test]
    fn a_held_move_stack_is_popped_at_start() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.path = Path::from_slice(&[Coord::new(5, 6)]).unwrap();
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[entry().with(MOVE_STACK, 1), probe(Label::None)]));
        let mut fx = Box::new(Fx::new());
        assert_eq!(m.run::<T>(&mut ctx, &mut fx), Halt::Decision);
        let got = m.current().unwrap();
        assert_eq!((got.step, got.p[0]), (StepId::NoOp, 0));
        assert_eq!(Coord::unpack(got.p[2]), Coord::new(5, 6));
        assert_eq!(got.p[3], UNSEEN, "MOVE_START comes with the command only");
        assert!(ctx.path.is_empty());
    }

    /// The dodge and rush marks come from the recomputed move square of the target.
    #[test]
    fn the_move_square_sets_dodging_and_going_for_it() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.current_move = 6;
        ctx.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        // An away player with tackle zones next to the mover.
        ctx.pos.board.set_coord(40, Coord::new(4, 4));
        ctx.pos.board.set_state(40, PState(STANDING));
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
        assert!(ctx.pos.acting.flag(ap::DODGING) && ctx.pos.acting.flag(ap::GOES_FOR_IT));
    }

    /// MOVE_NEEDS_SERVER_MOVE_SQUARE: a target without a move square (no movement left) ends
    /// the move with an empty MOVE_STACK at the end label.
    #[test]
    fn a_target_without_a_move_square_ends_the_move() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.current_move = 8;
        ctx.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        assert_eq!(m.apply::<T>(&mut ctx, path(&[(6, 5), (7, 5)]), &mut fx), Halt::Decision);
        let got = m.current().unwrap();
        assert_eq!(got.label, Label::END_MOVING);
        assert_eq!(got.p[0], 0);
        assert_eq!(got.p[2], UNSEEN);
        assert!(ctx.path.is_empty());
        assert!(!ctx.pos.acting.flag(ap::HAS_MOVED));
    }

    /// TRIM_UNSAFE_MOVE_STACK: a path whose first square is not next to the player is emptied
    /// and the step goes to its end label; only MOVE_START is published.
    #[test]
    fn a_path_that_does_not_start_next_to_the_player_goes_to_the_end() {
        let mut ctx = mover(PlayerAction::Move);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(8, 5)]), &mut fx);
        let got = m.current().unwrap();
        assert_eq!(got.label, Label::END_MOVING);
        assert_eq!((got.p[0], got.p[5]), (UNSEEN, 1));
        assert_eq!(Coord::unpack(got.p[3]), Coord::new(5, 5));
        assert!(!ctx.pos.acting.flag(ap::HAS_MOVED));
    }

    /// The trim cuts the path before the first square that needs a roll (here the rush).
    #[test]
    fn the_path_is_trimmed_before_a_rush() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.current_move = 4;
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5), (7, 5), (8, 5), (9, 5)]), &mut fx);
        // Squares 5 and 6 of the move are free, the third of the path would be a rush.
        assert_eq!(ctx.path.as_slice(), [Coord::new(7, 5)]);
        assert_eq!(m.current().unwrap().p[0], 1);
    }

    /// A failed Blood Lust roll discards the first delivered path.
    #[test]
    fn the_blood_lust_debt_discards_the_path() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, true);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
        let got = m.current().unwrap();
        assert_eq!((got.label, got.p[0], got.p[5]), (Label::END_MOVING, 0, 1));
        assert!(!ctx.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));
        assert!(!ctx.pos.acting.flag(ap::HAS_MOVED));
    }

    /// step_init_moving.rs tests: a rooted player that has not moved ends its action on the
    /// first path and uses no turn action; one that has moved is not stopped here.
    /// engine: step_init_moving.rs::a_pinned_players_first_move_ends_the_activation
    #[test]
    fn a_rooted_mover_ends_its_action_on_the_first_path() {
        let mut ctx = mover(PlayerAction::HandOverMove);
        ctx.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
        let got = m.current().unwrap();
        assert_eq!((got.label, got.p[4]), (Label::END_MOVING, 2));
        assert!(!ctx.pos.turn[0].flag(td::HAND_OVER_USED));
        assert!(!ctx.pos.acting.flag(ap::HAS_MOVED));
    }

    /// engine: step_init_moving.rs::a_pinned_players_first_move_ends_the_activation (above) and
    /// step_init_moving.rs::a_pinned_player_that_has_already_moved_is_not_guarded: a rooted
    /// player that has moved is not guarded: the action is not ended (no END_PLAYER_ACTION),
    /// the path is processed as any other. The engine test pins the base revision, where the
    /// square is taken; from MOVE_NEEDS_SERVER_MOVE_SQUARE on (the fast core) a rooted player
    /// has no move square, so the move ends with an empty MOVE_STACK.
    #[test]
    fn a_rooted_mover_that_has_moved_is_not_guarded() {
        let mut ctx = mover(PlayerAction::HandOverMove);
        ctx.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
        ctx.pos.acting.set_flag(ap::HAS_MOVED, true);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
        let got = m.current().unwrap();
        assert_eq!((got.label, got.p[0], got.p[4]), (Label::END_MOVING, 0, 0));
        assert_eq!(Coord::unpack(got.p[3]), Coord::new(5, 5), "MOVE_START: the command was processed");
    }

    /// engine: step_init_moving.rs::blood_lust_blitzer_is_offered_its_move_not_auto_dispatched,
    /// step_init_moving.rs::blood_lust_blitzer_is_offered_its_move_after_the_block,
    /// step_init_moving.rs::blood_lust_move_already_under_way_is_offered_the_rest_of_its_move:
    /// a player suffering Blood Lust with an empty move stack is asked for his move: the step
    /// waits, nothing is dispatched and the action does not end.
    #[test]
    fn a_blood_lust_player_is_offered_its_move() {
        for (action, extra) in [
            (PlayerAction::BlitzMove, 0),
            (PlayerAction::BlitzMove, ap::HAS_BLOCKED),
            (PlayerAction::Move, ap::HAS_MOVED),
        ] {
            let mut ctx = mover(action);
            ctx.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
            if extra != 0 {
                ctx.pos.acting.set_flag(extra, true);
            }
            ctx.pos.g.defender = 40;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut ctx, &mut entry(), &mut fx), Flow::Continue, "{action:?} {extra}");
            assert!(published(&fx).is_empty());
            assert_eq!(ctx.pos.acting.action, Some(action));
        }
    }

    /// The per-action turn flags of the first square.
    #[test]
    fn the_first_square_uses_the_turn_action() {
        for (action, bit) in [
            (PlayerAction::HandOverMove, td::HAND_OVER_USED),
            (PlayerAction::PassMove, td::PASS_USED),
            (PlayerAction::FoulMove, td::FOUL_USED),
            (PlayerAction::ThrowTeamMateMove, td::TTM_USED),
            (PlayerAction::KickTeamMateMove, td::KTM_USED),
            (PlayerAction::SecureTheBall, td::SECURE_THE_BALL_USED),
            (PlayerAction::PuntMove, td::PUNT_USED),
        ] {
            let mut ctx = mover(action);
            let (mut m, mut fx) = waiting(&mut ctx, entry());
            m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
            assert!(ctx.pos.turn[0].flag(bit), "{action:?}");
            assert!(!ctx.pos.turn[1].flag(bit), "{action:?}");
        }
        // A plain move uses none.
        let mut ctx = mover(PlayerAction::Move);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx);
        assert_eq!(ctx.pos.turn[0].flags, td::TURN_STARTED);
    }

    /// The first blitz square uses up the blitz, names the blitzing player and commits the
    /// target selection; with the blitz already used the blitzing player stays.
    #[test]
    fn a_first_blitz_square_uses_up_the_blitz() {
        let mut ctx = mover(PlayerAction::BlitzMove);
        ctx.pos.target = Some(crate::state::TargetSel::NEW);
        let slot = ctx.pos.acting.slot;
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        assert_eq!(m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx), Halt::Decision);
        assert!(ctx.pos.turn[0].flag(td::BLITZ_USED));
        assert_eq!(ctx.pos.turn[0].blitzing, slot);
        assert!(ctx.pos.target.unwrap().committed);
        let mut ctx = mover(PlayerAction::BlitzMove);
        ctx.pos.turn[0].set_flag(td::BLITZ_USED, true);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        assert_eq!(m.apply::<T>(&mut ctx, path(&[(6, 5)]), &mut fx), Halt::Decision);
        assert_eq!(m.current().unwrap().p[0], 0);
        assert_eq!(ctx.pos.turn[0].blitzing, NO_SLOT);
    }

    /// END_TURN: END_TURN and CHECK_FORGO at the end label.
    #[test]
    fn end_turn_goes_to_the_end_label() {
        let mut ctx = mover(PlayerAction::Move);
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, Action::new(act::END_TURN, 0, 0), &mut fx);
        let got = m.current().unwrap();
        assert_eq!((got.label, got.p[4], got.p[5]), (Label::END_MOVING, 1 | 4, 2));
    }

    /// The deselect: END_PLAYER_ACTION at the end label, stalling reset; a stand-up that took
    /// no square is not a move.
    #[test]
    fn the_deselect_ends_the_action_and_undoes_an_unused_stand_up() {
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.set_flag(ap::STANDING_UP, true);
        ctx.pos.acting.set_flag(ap::HAS_MOVED, true);
        ctx.pos.g.stalling = true;
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx);
        let got = m.current().unwrap();
        assert_eq!((got.label, got.p[4], got.p[5]), (Label::END_MOVING, 2, 1));
        assert!(!ctx.pos.acting.flag(ap::HAS_MOVED));
        assert!(!ctx.pos.g.stalling);
        // After a square was taken both stay.
        let mut ctx = mover(PlayerAction::Move);
        ctx.pos.acting.set_flag(ap::STANDING_UP | ap::HAS_MOVED | ap::TOOK_SQUARE, true);
        ctx.pos.g.stalling = true;
        let (mut m, mut fx) = waiting(&mut ctx, entry());
        m.apply::<T>(&mut ctx, Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx);
        assert!(ctx.pos.acting.flag(ap::HAS_MOVED));
        assert!(ctx.pos.g.stalling);
    }

    /// A gaze victim: the action becomes GAZE, the victim the defender, next step.
    #[test]
    fn a_gaze_victim_turns_the_action_into_a_gaze() {
        let mut ctx = mover(PlayerAction::GazeMove);
        let mut fx = Box::new(Fx::new());
        let mut e = entry().with(GAZE_VICTIM, 40);
        assert_eq!(start(&mut ctx, &mut e, &mut fx), Flow::Next);
        assert_eq!(ctx.pos.acting.action, Some(PlayerAction::Gaze));
        assert_eq!(ctx.pos.g.defender, 40);
        // Slot 0 given as a parameter is a victim; a new entry's zero word is none.
        let mut ctx = mover(PlayerAction::GazeMove);
        let mut e = Entry::new(StepId::InitMoving);
        assert_eq!(start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        set_param(&mut e, &Param { key: ParamKey::GazeVictimId, v: 0 });
        assert_eq!(start(&mut ctx, &mut e, &mut fx), Flow::Next);
        assert_eq!(ctx.pos.g.defender, 0);
    }

    /// The flags a parameter set end the step at `start`, END_TURN first.
    #[test]
    fn start_ends_on_the_stored_flags() {
        let mut ctx = mover(PlayerAction::Move);
        let mut fx = Box::new(Fx::new());
        let mut e = entry().with(END_TURN, 1).with(END_PLAYER_ACTION, 1).with(GAZE_VICTIM, 40);
        assert_eq!(start(&mut ctx, &mut e, &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!(ctx.pos.acting.action, Some(PlayerAction::Move));
    }

    /// `use_fumblerooskie_adds_report_and_sets_pending_when_moving_and_carrying_ball`,
    /// `use_fumblerooskie_is_noop_without_ball`: the held ball of a moving player starts to
    /// move and the mark is pending; the step waits again for the path.
    #[test]
    fn the_fumblerooskie_drops_the_held_ball() {
        let use_it = Action::new(act::USE_SKILL, 1, crate::enums::SkillId::Fumblerooskie as i16);
        for (action, held, dropped) in [
            (PlayerAction::PassMove, true, true),
            (PlayerAction::Move, false, false),
            (PlayerAction::Pass, true, false),
        ] {
            let mut ctx = mover(action);
            ctx.pos.g.ball_in_play = true;
            ctx.pos.g.ball_moving = false;
            ctx.pos.g.ball = if held { ctx.pos.board.coord(P) } else { Coord::new(1, 1) };
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut ctx, &mut entry(), &use_it, &mut fx), Flow::Continue, "{action:?}");
            assert_eq!((ctx.pos.g.ball_moving, ctx.pos.acting.flag(ap::FUMBLEROOSKIE_PENDING)), (dropped, dropped), "{action:?}");
        }
    }

    #[test]
    fn other_commands_are_unported() {
        let mut ctx = mover(PlayerAction::Move);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut ctx, &mut entry(), &Action::new(act::ACTIVATE, 3, 0), &mut fx), Flow::Unported);
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// step_init_moving.rs, the `Action::Pass` arm: a PASS_MOVE (or PASS) player's throw sets
    /// the pass coordinate, the thrower and the thrower action PASS, dispatches PASS to the
    /// end label and publishes the catcher on the square (none for an empty square). Out of
    /// range (`ignores_client_pass`): the dispatch alone, nothing is set.
    #[test]
    fn a_pass_of_a_pass_move_player_is_dispatched() {
        for (target, catcher) in [(Coord::new(8, 5), 4i32), (Coord::new(8, 6), NO_PLAYER as i32)] {
            let mut ctx = mover(PlayerAction::PassMove);
            ctx.pos.board.set_coord(4, Coord::new(8, 5));
            ctx.pos.board.set_state(4, PState(STANDING | BIT_ACTIVE));
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::PASS, target.pack(), 0);
            assert_eq!(command(&mut ctx, &mut entry(), &a, &mut fx), Flow::Goto(Label::END_MOVING));
            assert_eq!(
                published(&fx),
                vec![(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32), (ParamKey::CatcherId, catcher)]
            );
            let g = &ctx.pos.g;
            assert_eq!((g.pass_coordinate, g.thrower, g.thrower_action), (target, P, Some(PlayerAction::Pass)));
            assert_eq!(ctx.pos.acting.action, Some(PlayerAction::PassMove));
            assert_eq!(ctx.dice.calls, 0);
        }
        // (5, 5) to (25, 5) is out of range.
        let mut ctx = mover(PlayerAction::PassMove);
        let before = ctx.pos.g;
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::PASS, Coord::new(25, 5).pack(), 0);
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32)]);
        assert!(ctx.pos.g == before);
        // Another declared action is not played.
        let mut ctx = mover(PlayerAction::Move);
        let a = Action::new(act::PASS, Coord::new(8, 5).pack(), 0);
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut Fx::new()), Flow::Unported);
    }

    /// The `Action::HandOff` arm: the receiver's square is the pass coordinate, the acting
    /// player the thrower with HAND_OVER, which is dispatched with the receiver as the catcher.
    #[test]
    fn a_hand_off_of_a_hand_over_move_player_is_dispatched() {
        let mut ctx = mover(PlayerAction::HandOverMove);
        ctx.pos.board.set_coord(4, Coord::new(6, 5));
        ctx.pos.board.set_state(4, PState(STANDING | BIT_ACTIVE));
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::HAND_OFF, 4, 0);
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::HandOver as i32), (ParamKey::CatcherId, 4)]);
        let g = &ctx.pos.g;
        assert_eq!((g.pass_coordinate, g.thrower, g.thrower_action), (Coord::new(6, 5), P, Some(PlayerAction::HandOver)));
        let mut ctx = mover(PlayerAction::PassMove);
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut Fx::new()), Flow::Unported);
    }

    /// step_init_moving.rs `handle_command_foul_on_foul_move_dispatches_foul`: a FOUL_MOVE
    /// player who has not fouled dispatches FOUL with the target as the block defender; one who
    /// has fouled, or another action, runs `execute_step` (no dispatch).
    #[test]
    fn a_foul_of_a_foul_move_player_is_dispatched() {
        let mut ctx = mover(PlayerAction::FoulMove);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::FOUL, 4, 0);
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut fx), Flow::Goto(Label::END_MOVING));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Foul as i32), (ParamKey::BlockDefenderId, 4)]);
        for (action, fouled) in [(PlayerAction::FoulMove, true), (PlayerAction::Move, false)] {
            let mut ctx = mover(action);
            ctx.pos.acting.set_flag(ap::HAS_FOULED, fouled);
            let mut fx = Box::new(Fx::new());
            command(&mut ctx, &mut entry(), &a, &mut fx);
            assert!(!published(&fx).iter().any(|(k, _)| *k == ParamKey::DispatchPlayerAction));
        }
    }

    /// The `Action::Block` arm: a BLITZ_MOVE or KICK_EM_BLITZ player that has not blocked
    /// dispatches BLITZ or KICK_EM_BLITZ with USING_CHAINSAW false and the defender; a Putrid
    /// Regurgitation blitz dispatches BLITZ after a block too; any other player runs
    /// `execute_step` (no dispatch). A block naming the acting player is refused (the step
    /// waits, the Blood Lust discard stays owed).
    #[test]
    fn a_block_of_a_blitzing_player_is_dispatched() {
        let a = Action::new(act::BLOCK, 4, 0);
        for (action, blocked, dispatch) in [
            (PlayerAction::BlitzMove, false, Some(PlayerAction::Blitz)),
            (PlayerAction::KickEmBlitz, false, Some(PlayerAction::KickEmBlitz)),
            (PlayerAction::PutridRegurgitationBlitz, true, Some(PlayerAction::Blitz)),
            (PlayerAction::BlitzMove, true, None),
            (PlayerAction::KickEmBlitz, true, None),
            (PlayerAction::Move, false, None),
        ] {
            let mut ctx = mover(action);
            ctx.pos.acting.set_flag(ap::HAS_BLOCKED, blocked);
            let mut fx = Box::new(Fx::new());
            let flow = command(&mut ctx, &mut entry(), &a, &mut fx);
            match dispatch {
                Some(d) => {
                    assert_eq!(flow, Flow::Goto(Label::END_MOVING), "{action:?}");
                    assert_eq!(
                        published(&fx),
                        vec![(ParamKey::DispatchPlayerAction, d as i32), (ParamKey::UsingChainsaw, 0), (ParamKey::BlockDefenderId, 4)],
                        "{action:?}"
                    );
                }
                None => assert!(!published(&fx).iter().any(|(k, _)| *k == ParamKey::DispatchPlayerAction), "{action:?}"),
            }
        }
        let mut ctx = mover(PlayerAction::KickEmBlitz);
        ctx.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut ctx, &mut entry(), &Action::new(act::BLOCK, P as i16, 0), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert!(ctx.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));
    }

    /// The `Action::BlitzMove` arm: the path is taken like a move's (the first square popped,
    /// the move start published), with no pinned check; an empty path runs `execute_step`.
    #[test]
    fn a_blitz_move_takes_its_path() {
        let mut ctx = mover(PlayerAction::KickEmBlitz);
        let from = ctx.pos.board.coord(P);
        let to = from.add(1, 0);
        let mut a = Action::new(act::BLITZ_MOVE, 0, 0);
        a.path = Path::from_slice(&[to]).unwrap();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut ctx, &mut entry(), &a, &mut fx), Flow::Next);
        let p = published(&fx);
        assert!(p.contains(&(ParamKey::CoordinateTo, to.pack() as i32)), "{p:?}");
        assert_eq!(p.last(), Some(&(ParamKey::MoveStart, from.pack() as i32)));
        assert!(ctx.pos.active_turn().flag(td::BLITZ_USED));
    }

    /// `set_parameter`: the six keys, nothing consumed; a real re-roll setting cannot be held.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::InitMoving);
        for (key, v, at, want) in [
            (ParamKey::GotoLabelOnEnd, Label::END_MOVING as i32, GOTO_ON_END, Label::END_MOVING as i16),
            (ParamKey::MoveStack, 4, MOVE_STACK, 1),
            (ParamKey::GazeVictimId, 40, GAZE_VICTIM, 40),
            (ParamKey::EndTurn, 1, END_TURN, 1),
            (ParamKey::EndPlayerAction, 1, END_PLAYER_ACTION, 1),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
            assert_eq!(e.p[at], want);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 0 }), Recv::Pass);
        assert_eq!(e.p[MOVE_STACK], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallAndChainRrSetting, v: NONE as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallAndChainRrSetting, v: 1 }), Recv::Unknown);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateTo, v: 3 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
