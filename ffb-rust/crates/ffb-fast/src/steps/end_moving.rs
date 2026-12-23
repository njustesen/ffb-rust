//! bb2025 `StepEndMoving`: `ffb-engine/src/step/bb2025/move_/step_end_moving.rs`.
//!
//! Ported: `execute_step` for a moving action without a dispatch: the defender reset, the
//! touchdown and Secure the Ball checks, the end of the action or the turn (branch 1), the rest
//! of the path as the next Move sequence (branch 4), the next Move sequence while a move is
//! possible (branch 5) and the end of the action (branch 6).
//!
//! A BLITZ_MOVE gets the BlitzMove sequence in branch 4 and 5, where it also goes on while the
//! chosen target is adjacent.
//!
//! Unported: a dispatched player action, a block defender (branch 2), a non-moving player
//! action (branch 3), KICK_EM_BLITZ and PUTRID_REGURGITATION_MOVE, and in branch 5 the actions whose own test needs
//! state that is not carried (hand over, foul, gaze, throw and kick team-mate).
//!
//! Payload: end turn, end player action, feeding allowed (the value + 1; 0 = `None`), whether
//! a move stack is held (the squares are `Ctx::path`), check forgo. `move_start` has no JSON key: it lives in `Entry::phase` ([`start_word`]).
//! Not held: the blood lust action, the block defender, the thrown player, the chainsaw and
//! block kind flags, the dispatched action; a parameter that sets one answers `Recv::Unknown`.

use crate::acting::Unported;
use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_moving, is_next_move_possible, update_move_squares};
use crate::rules::Ctx;
use crate::select::has_ball;
use crate::seqs::{self, BlitzMoveParams, EndPlayerActionParams, MoveParams};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::{Field, FieldKind, NONE, NO_PLAYER};

pub const END_TURN: usize = 0;
pub const END_PLAYER_ACTION: usize = 1;
/// 0 = `None` (the engine then takes true), 1 = `Some(false)`, 2 = `Some(true)`.
pub const FEEDING_ALLOWED: usize = 2;
/// 1 when the step holds a move stack with squares.
pub const MOVE_STACK: usize = 3;
pub const CHECK_FORGO: usize = 4;

/// `Entry::phase` for a move start that does not fit (a square index above 253).
pub const START_UNHELD: u8 = 255;

pub const FIELDS: &[Field] = &[
    Field::flag("endTurn", END_TURN),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("feedingAllowed", FEEDING_ALLOWED).plus_one(),
    Field::new("moveStack", MOVE_STACK, FieldKind::NonEmpty, 0),
    Field::flag("checkForgo", CHECK_FORGO),
];
pub const UNSET: &[&str] = &["dispatchPlayerAction", "blockDefenderId", "usingChainsaw", "thrownPlayerId", "playerAction"];

/// `move_start` as `Entry::phase`: 0 = none, square index + 1, [`START_UNHELD`] when that does
/// not fit in the byte.
pub fn start_word(c: Coord) -> u8 {
    if !c.is_on_pitch() {
        return if c.is_none() { 0 } else { START_UNHELD };
    }
    let i = c.index() + 1;
    if i < START_UNHELD as usize {
        i as u8
    } else {
        START_UNHELD
    }
}

/// `util_server_steps::check_touchdown`.
fn check_touchdown(pos: &Position) -> bool {
    if !pos.g.ball_in_play || pos.g.ball_moving || !pos.g.ball.is_on_pitch() {
        return false;
    }
    let carrier = pos.board.player_at(pos.g.ball);
    if carrier == NO_SLOT {
        return false;
    }
    let Some(state) = pos.board.state(carrier) else { return false };
    if state.is_prone_or_stunned() {
        return false;
    }
    // ENDZONE_AWAY is x 25, ENDZONE_HOME x 0.
    if is_home_slot(carrier) {
        pos.g.ball.x == 25
    } else {
        pos.g.ball.x == 0
    }
}

fn end_action(e: &Entry, fx: &mut Fx) -> Flow {
    seqs::end_player_action(
        fx,
        &EndPlayerActionParams {
            // `feeding_allowed.unwrap_or(true)`
            feeding_allowed: e.p[FEEDING_ALLOWED] != 1,
            end_player_action: true,
            end_turn: e.p[END_TURN] != 0,
            check_forgo: e.p[CHECK_FORGO] != 0,
        },
    );
    Flow::Next
}

/// `start`: no dispatched action is held, so `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // END_MOVING_CLEARS_DEFENDER
    pos.g.defender = NO_SLOT;
    let slot = pos.acting.slot;
    let action = pos.acting.action;
    // No blood lust action is held, so `tries_to_secure_ball` is the action alone.
    let tries_to_secure_ball = action == Some(PlayerAction::SecureTheBall);
    let carries = slot != NO_SLOT && has_ball(pos, slot);
    let secure_the_ball_failed = e.p[END_PLAYER_ACTION] != 0 && tries_to_secure_ball && !carries;
    if check_touchdown(pos) || secure_the_ball_failed {
        e.p[END_TURN] = 1;
    }
    // Branch 1.
    if e.p[END_TURN] != 0 || e.p[END_PLAYER_ACTION] != 0 {
        return end_action(e, fx);
    }
    // Branch 2 needs a block defender, which is not held.
    // Branch 3: a non-moving action pushes its own sequence.
    if slot != NO_SLOT {
        if let Some(a) = action {
            let pass_without_ball = (a == PlayerAction::Pass || a == PlayerAction::HandOver) && !carries;
            if !is_moving(a) && !pass_without_ball {
                return Flow::Unported;
            }
        }
    }
    // `is_blitz_move`: BLITZ_MOVE alone is ported.
    let blitz_move = action == Some(PlayerAction::BlitzMove);
    let blitz_kind = matches!(action, Some(PlayerAction::KickEmBlitz) | Some(PlayerAction::PutridRegurgitationMove));
    // Branch 4: the rest of the path.
    if e.p[MOVE_STACK] != 0 {
        if blitz_kind || ctx.path.is_empty() || e.phase == START_UNHELD {
            return Flow::Unported;
        }
        let move_start = if e.phase == 0 { Coord::NONE } else { Coord::from_index(e.phase as usize - 1) };
        if blitz_move {
            seqs::blitz_move(fx, &BlitzMoveParams { move_stack_len: ctx.path.len(), gaze_victim: NO_SLOT, move_start });
            return Flow::Next;
        }
        seqs::move_(
            fx,
            &MoveParams { move_stack_len: ctx.path.len(), gaze_victim: NO_SLOT, move_start, bloodlust_action: None },
        );
        return Flow::Next;
    }
    // Branch 5.
    if blitz_kind {
        return Flow::Unported;
    }
    // `adjacent_target`: the selected player of the target selection stands next to the
    // acting player.
    let adjacent_target = slot != NO_SLOT
        && pos.target.is_some_and(|t| {
            t.selected != NO_SLOT && {
                let (at, own) = (pos.board.coord(t.selected), pos.board.coord(slot));
                at.is_some() && own.is_some() && at.is_adjacent(own)
            }
        });
    let can_make_next_move = if is_next_move_possible(pos, false) || (blitz_move && adjacent_target) {
        true
    } else {
        match action {
            Some(PlayerAction::PassMove) | Some(PlayerAction::PuntMove) => carries,
            Some(PlayerAction::HandOverMove)
            | Some(PlayerAction::FoulMove)
            | Some(PlayerAction::GazeMove)
            | Some(PlayerAction::KickTeamMateMove)
            | Some(PlayerAction::ThrowTeamMateMove) => return Flow::Unported,
            _ => false,
        }
    };
    if can_make_next_move {
        let jumping = pos.acting.flag(ap::JUMPING);
        if let Err(Unported(_)) = update_move_squares(pos, jumping) {
            return Flow::Unported;
        }
        if blitz_move {
            // `update_dice_decorations` is display.
            seqs::blitz_move(fx, &BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE });
            return Flow::Next;
        }
        seqs::move_(
            fx,
            &MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None },
        );
        return Flow::Next;
    }
    // Branch 6.
    end_action(e, fx)
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let v = p.v as i16;
    match p.key {
        ParamKey::EndTurn => e.p[END_TURN] = (v != 0) as i16,
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = (v != 0) as i16,
        ParamKey::CheckForgo => e.p[CHECK_FORGO] = (v != 0) as i16,
        ParamKey::FeedingAllowed => e.p[FEEDING_ALLOWED] = 1 + (v != 0) as i16,
        ParamKey::MoveStack => e.p[MOVE_STACK] = (v > 0) as i16,
        ParamKey::MoveStart => e.phase = start_word(Coord::unpack(v)),
        ParamKey::BloodLustAction | ParamKey::DispatchPlayerAction => {
            if v != NONE {
                return Recv::Unknown;
            }
        }
        ParamKey::ThrownPlayerId => {
            if v != NO_PLAYER {
                return Recv::Unknown;
            }
        }
        // The engine stores `Some(id)` whatever the id.
        ParamKey::BlockDefenderId => return Recv::Unknown,
        ParamKey::UsingChainsaw => {
            if v != 0 {
                return Recv::Unknown;
            }
        }
        // Stored by the engine, not consumed.
        ParamKey::UsingStab | ParamKey::UsingVomit | ParamKey::UsingBreatheFire | ParamKey::UsingChomp => {
            return if v != 0 { Recv::Unknown } else { Recv::Pass };
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::stat;

    fn ctx() -> Box<Ctx<SeededDice>> {
        Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY })
    }

    fn mover(c: &mut Ctx<SeededDice>, at: Coord, ma: i8, current_move: i16) {
        c.pos.board.set_coord(3, at);
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.players[3].stats[stat::MA] = ma;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.current_move = current_move;
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx.pushed().to_vec())
    }

    #[test]
    fn end_player_action_pushes_the_end_sequence_and_clears_the_defender() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.g.defender = 40;
        let mut e = Entry::labelled(StepId::EndMoving, Label::END_MOVING);
        e.p[END_PLAYER_ACTION] = 1;
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
        assert_eq!(pushed.last().unwrap().step, StepId::EndFeeding);
    }

    #[test]
    fn a_held_path_pushes_the_next_move_sequence() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
        let mut e = Entry::new(StepId::EndMoving);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 }), Recv::Consumed);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(4, 5).pack() as i32 }), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(pushed.last().unwrap().step, StepId::EndMoving);
    }

    #[test]
    fn a_move_start_that_does_not_fit_is_unported_only_when_read() {
        let mut c = ctx();
        mover(&mut c, Coord::new(20, 5), 6, 1);
        c.path = Path::from_slice(&[Coord::new(21, 5)]).unwrap();
        let mut e = Entry::new(StepId::EndMoving);
        set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(19, 5).pack() as i32 });
        assert_eq!(e.phase, START_UNHELD);
        assert_eq!(run(&mut c, &mut e).0, Flow::Unported);
        e.p[MOVE_STACK] = 0;
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
    }

    #[test]
    fn the_move_start_round_trips_through_the_phase() {
        for c in [Coord::new(0, 0), Coord::new(4, 5), Coord::new(16, 13)] {
            let w = start_word(c);
            assert!(w != 0 && w != START_UNHELD);
            assert_eq!(Coord::from_index(w as usize - 1), c);
        }
        assert_eq!(start_word(Coord::NONE), 0);
        assert_eq!(start_word(Coord::new(16, 14)), START_UNHELD);
    }

    #[test]
    fn move_left_pushes_a_move_sequence_and_updates_the_move_squares() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.move_squares.as_slice().len(), 8);
    }

    #[test]
    fn no_move_left_ends_the_action() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 6);
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
        assert_eq!(e.p[END_TURN], 0);
    }

    #[test]
    fn a_touchdown_sets_end_turn() {
        let mut c = ctx();
        mover(&mut c, Coord::new(25, 5), 6, 1);
        c.pos.g.ball = Coord::new(25, 5);
        c.pos.g.ball_in_play = true;
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e.p[END_TURN], 1);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
    }

    #[test]
    fn no_touchdown_for_a_prone_carrier_or_a_moving_ball() {
        let mut c = ctx();
        mover(&mut c, Coord::new(25, 5), 6, 1);
        c.pos.g.ball = Coord::new(25, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        assert!(!check_touchdown(&c.pos));
        c.pos.g.ball_moving = false;
        assert!(check_touchdown(&c.pos));
        c.pos.board.set_state(3, PState(PRONE | BIT_ACTIVE));
        assert!(!check_touchdown(&c.pos));
        // An away carrier scores at x 0, not at x 25.
        c.pos.board.set_coord(40, Coord::new(25, 6));
        c.pos.board.set_state(40, PState(STANDING));
        c.pos.g.ball = Coord::new(25, 6);
        assert!(!check_touchdown(&c.pos));
    }

    #[test]
    fn a_failed_secure_the_ball_ends_the_turn() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::SecureTheBall);
        let mut e = Entry::new(StepId::EndMoving);
        e.p[END_PLAYER_ACTION] = 1;
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(e.p[END_TURN], 1);
    }

    #[test]
    fn a_non_moving_action_and_the_other_blitz_kinds_are_unported() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::Block);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::EndMoving)).0, Flow::Unported);
        c.pos.acting.action = Some(PlayerAction::KickEmBlitz);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::EndMoving)).0, Flow::Unported);
    }

    /// A BLITZ_MOVE with a move left goes on with the BlitzMove sequence.
    #[test]
    fn a_blitz_move_goes_on_with_the_blitz_move_sequence() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        let (flow, pushed) = run(&mut c, &mut Entry::new(StepId::EndMoving));
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::blitz_move(&mut want, &seqs::BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE });
        assert_eq!(pushed, want.pushed().to_vec());
    }

    /// `set_parameter_feeding_allowed_accepted`, `feeding_allowed_defaults_to_true_when_not_set`:
    /// the EndPlayerAction sequence gets the value, true when none was given.
    #[test]
    fn feeding_allowed_goes_into_the_end_of_the_action() {
        for (given, feeding_allowed) in [(None, true), (Some(1), true), (Some(0), false)] {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 6);
            let mut e = Entry::new(StepId::EndMoving);
            if let Some(v) = given {
                assert_eq!(set_param(&mut e, &Param { key: ParamKey::FeedingAllowed, v }), Recv::Consumed);
            }
            assert_eq!(e.p[FEEDING_ALLOWED], given.map_or(0, |v| v as i16 + 1));
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            let mut want = Box::new(Fx::new());
            seqs::end_player_action(
                &mut want,
                &EndPlayerActionParams { feeding_allowed, end_player_action: true, end_turn: false, check_forgo: false },
            );
            assert_eq!(pushed, want.pushed().to_vec());
        }
    }

    #[test]
    fn parameters_are_consumed_as_the_engine_does() {
        let mut e = Entry::new(StepId::EndMoving);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::EndTurn, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::FeedingAllowed, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::FeedingAllowed, 0), Recv::Consumed);
        assert_eq!(give(ParamKey::UsingChainsaw, 0), Recv::Consumed);
        assert_eq!(give(ParamKey::UsingStab, 0), Recv::Pass);
        assert_eq!(give(ParamKey::UsingStab, 1), Recv::Unknown);
        assert_eq!(give(ParamKey::BlockDefenderId, 4), Recv::Unknown);
        assert_eq!(give(ParamKey::BloodLustAction, NONE as i32), Recv::Consumed);
        assert_eq!(give(ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32), Recv::Unknown);
        assert_eq!(give(ParamKey::CoordinateFrom, 0), Recv::Pass);
        assert_eq!(e.p, [1, 1, 1, 0, 1, 0]);
    }
}
