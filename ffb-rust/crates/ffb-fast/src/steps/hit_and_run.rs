//! bb2025 `StepHitAndRun`: `ffb-engine/src/step/bb2025/block/step_hit_and_run.rs`, in full.
//!
//! An acting player without a skill with `canMoveAfterBlock`, or a pinned one: the next step.
//! The end of the turn or of the action: the state is reset (below), the next step. No square
//! next to the player that is free with no player of the other team next to it (whatever that
//! player's state): the next step.
//!
//! Without a chosen square the step waits (turn mode HIT_AND_RUN): on the first wait the last
//! turn mode is saved in the step, the turn mode becomes the last one and then HIT_AND_RUN, and
//! the move squares are the free squares (no dodge, no rush). A chosen square (any square, as in
//! the engine): the ball that lies on the player's square and is not moving goes with him, he
//! stands on the square, his skill is marked used, the state is reset, and the PickUp /
//! CatchScatterThrowIn sequence follows (a failed pick-up goes to SCATTER_BALL).
//!
//! The reset: in turn mode HIT_AND_RUN the turn mode goes back to the last one (REGULAR when
//! there is none) and the saved mode becomes the last one again; the move squares are worked
//! out for the acting player. (The dice decorations are not carried.)
//!
//! Commands: the square (`act::HIT_AND_RUN`), CLIENT_END_TURN (the end of the turn); every
//! command reruns the step.
//!
//! Unported: a skill with the property other than Hit and Run, and the move squares
//! `moves::update_move_squares` does not hold (nothing is changed then).
//!
//! Payload: the two flags, the square (`Coord::pack` + 1, 0 = none) and the saved turn mode
//! (discriminant + 1, 0 = none). The engine's MOVE_SQUARE_ARRAY is always empty.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey as K, SkillId, StepId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::PState;
use crate::reroll::mark_skill_used;
use crate::rules::{act, Action, Ctx};
use crate::seq::{emit, Builder};
use crate::stack::Entry;
use crate::state::{ap, MoveSq, Position};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::{Field, FieldKind};

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
/// `coordinate`: `Coord::pack` + 1, 0 = none.
pub const COORD: usize = 1;
/// `saved_turn_mode`: discriminant + 1, 0 = none.
pub const SAVED: usize = 2;

/// `TurnMode::name`, in the order of `TurnMode::ALL`.
pub const TURN_MODE_NAMES: &[&str] = &[
    "regular", "setup", "kickoff", "perfectDefence", "solidDefence", "quickSnap", "highKick", "startGame", "blitz",
    "touchback", "interception", "endGame", "swarming", "kickoffReturn", "wizard", "passBlock", "dumpOff",
    "noPlayersToField", "bombHome", "bombAway", "bombHomeBlitz", "bombAwayBlitz", "illegalSubstitution",
    "selectBlitzTarget", "selectGazeTarget", "safePairOfHands", "selectBlockKind", "betweenTurns", "trickster",
    "raidingParty", "hitAndRun", "thenIStartedBlastin", "placeCarriedPlayer", "dwarfenWisdom", "dumpOffPassBlock",
];

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::new("fieldCoordinate", COORD, FieldKind::Coord, 0).plus_one(),
    Field::new("oldTurnMode", SAVED, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// The free squares next to the acting player (`find_squares`), in the order of
/// `Coord::neighbours`; their number.
fn find_squares(pos: &Position, out: &mut [MoveSq; 8]) -> usize {
    let slot = pos.acting.slot;
    let at = if slot == NO_SLOT { Coord::NONE } else { pos.board.coord(slot) };
    if !at.is_some() {
        return 0;
    }
    let opponents_home = !pos.g.home_playing;
    let mut n = 0;
    for c in at.neighbours() {
        if !c.is_on_pitch() || pos.board.player_at(c) != NO_SLOT {
            continue;
        }
        let mut free = true;
        for m in c.neighbours() {
            if !m.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(m);
            if s != NO_SLOT && is_home_slot(s) == opponents_home {
                free = false;
                break;
            }
        }
        if free {
            out[n] = MoveSq { c, dodge: 0, gfi: 0 };
            n += 1;
        }
    }
    n
}

/// `reset_state`, on `pos`; `false` for move squares that are not held.
fn reset_state(pos: &mut Position, e: &mut Entry) -> bool {
    if pos.g.turn_mode == TurnMode::HitAndRun {
        set_turn_mode(pos, pos.g.last_turn_mode.unwrap_or(TurnMode::Regular));
        if e.p[SAVED] != 0 {
            pos.g.last_turn_mode = Some(TurnMode::from_u8(e.p[SAVED] as u8 - 1));
            e.p[SAVED] = 0;
        }
    }
    let jumping = pos.acting.flag(ap::JUMPING);
    crate::moves::update_move_squares(pos, jumping).is_ok()
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || !ctx.pos.players[slot as usize].has_prop(prop::CAN_MOVE_AFTER_BLOCK) {
        return Flow::Next;
    }
    if ctx.pos.board.state(slot).unwrap_or(PState(0)).is_pinned() {
        return Flow::Next;
    }
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
        let (mut pos, mut entry) = (ctx.pos, *e);
        if !reset_state(&mut pos, &mut entry) {
            // (a) `update_move_squares` never errs.
            debug_assert!(false, "update_move_squares refused");
            return Flow::Unported;
        }
        (ctx.pos, *e) = (pos, entry);
        return Flow::Next;
    }
    let mut squares = [MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 }; 8];
    let n = find_squares(&ctx.pos, &mut squares);
    if n == 0 {
        return Flow::Next;
    }
    if e.p[COORD] == 0 {
        let pos = &mut ctx.pos;
        if pos.g.turn_mode != TurnMode::HitAndRun {
            e.p[SAVED] = match pos.g.last_turn_mode {
                None => 0,
                Some(m) => m as i16 + 1,
            };
            pos.g.last_turn_mode = Some(pos.g.turn_mode);
            set_turn_mode(pos, TurnMode::HitAndRun);
        }
        // `ReportSkillUse(acting, the skill with canMoveAfterBlock, true, MOVE_SQUARE)` (each
        // wait).
        if D::RECORDS && pos.players[slot as usize].has_skill(SkillId::HitAndRun) {
            use crate::report::{su, Rep};
            ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::HitAndRun, used: true, use_: su::MOVE_SQUARE, null_skill: false });
        }
        let pos = &mut ctx.pos;
        pos.move_squares.replace(&squares[..n]);
        return Flow::Continue;
    }
    // The skill the engine marks is the unused one with the property.
    if !ctx.pos.players[slot as usize].has_skill(SkillId::HitAndRun) {
        // (a, m37 round 6) Only Hit and Run carries `canMoveAfterBlock`, and the one temporary
        // property the fast core grants is Incorporeal's (`players::tracked_enhancement`).
        debug_assert!(false, "canMoveAfterBlock without Hit and Run");
        return Flow::Unported;
    }
    let (mut pos, mut entry) = (ctx.pos, *e);
    let dest = Coord::unpack(e.p[COORD] - 1);
    let old = pos.board.coord(slot);
    if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
        pos.g.ball = dest;
    }
    pos.board.set_coord(slot, dest);
    // `ReportHitAndRun(acting, direction)`: the direction from the old square to the new.
    if D::RECORDS {
        let dir = if old.is_some() { crate::report::dir_code((dest.x - old.x) as i32, (dest.y - old.y) as i32) } else { 1 };
        ctx.dice.report(crate::report::Rep::HitAndRun { slot, dir });
    }
    mark_skill_used(&mut pos, slot, SkillId::HitAndRun);
    if !reset_state(&mut pos, &mut entry) {
        // (a) `update_move_squares` never errs.
        debug_assert!(false, "update_move_squares refused");
        return Flow::Unported;
    }
    (ctx.pos, *e) = (pos, entry);
    pick_up_catch_scatter(fx);
    Flow::Next
}

/// `sequences::pick_up_catch_scatter_sequence`.
pub fn pick_up_catch_scatter(fx: &mut Fx) {
    static T: crate::seq::Template = crate::seq::Template::new();
    emit(fx, &T, pick_up_catch_scatter_build);
}

fn pick_up_catch_scatter_build(seq: &mut Builder) {
    seq.add(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::SCATTER_BALL as i32)]);
    seq.jump(Label::NEXT);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL, &[]);
    seq.add_labelled(StepId::NextStep, Label::NEXT, &[]);
}

/// `handle_command`: the square, or the end of the turn; then `execute_step`, whatever the
/// command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::HIT_AND_RUN => e.p[COORD] = a.a + 1,
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: stored, nothing consumed (the engine step has no `consumes_parameter`).
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let bit = match p.key {
        K::EndTurn => F_END_TURN,
        K::EndPlayerAction => F_END_PLAYER_ACTION,
        _ => return Recv::Pass,
    };
    e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::pstate::{BIT_ACTIVE, MOVING};
    use crate::state::SkillSet;

    const ATT: u8 = 3;
    const OPP: u8 = 40;

    fn game(skill: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.last_turn_mode = Some(TurnMode::Kickoff);
        pos.acting.slot = ATT;
        pos.board.set_coord(ATT, Coord::new(10, 7));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        // A prone opponent two squares east: the three squares east of the attacker are not
        // free (`find_squares_excludes_square_adjacent_to_prone_opponent`).
        pos.board.set_coord(OPP, Coord::new(12, 7));
        pos.board.set_state(OPP, PState(crate::pstate::PRONE));
        if skill {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::HitAndRun);
            pos.players[ATT as usize].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry, a: Option<Action>) -> (Flow, Vec<StepId>) {
        let mut fx = Box::new(Fx::new());
        let flow = match a {
            None => start(c, e, &mut fx),
            Some(a) => command(c, e, &a, &mut fx),
        };
        assert_eq!(c.dice.calls, 0);
        (flow, fx.pushed().iter().map(|e| e.step).collect())
    }

    /// `no_hit_and_run_skill_returns_next_step`, `end_turn_with_skill_returns_next_step`,
    /// `set_parameter_end_turn_accepted`, `set_parameter_end_player_action_accepted`,
    /// `a_chomped_attacker_may_hit_and_run_in_bb2020_but_not_bb2025` (pinned): without the
    /// skill, the next step; the end of the turn or of the action with it: the next step, the
    /// turn mode reset.
    #[test]
    fn no_skill_or_the_end_goes_on() {
        assert_eq!(run(&mut game(false), &mut Entry::new(StepId::HitAndRun), None).0, Flow::Next);
        for key in [K::EndTurn, K::EndPlayerAction] {
            let mut c = game(true);
            let mut e = Entry::new(StepId::HitAndRun);
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(run(&mut c, &mut e, None), (Flow::Next, vec![]));
        }
        // A pinned (rooted) player: the next step.
        let mut c = game(true);
        c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE | crate::pstate::BIT_ROOTED));
        assert_eq!(run(&mut c, &mut Entry::new(StepId::HitAndRun), None).0, Flow::Next);
    }

    /// `eligible_squares_populate_move_squares_and_set_hit_and_run_mode`: the wait: turn mode
    /// HIT_AND_RUN, the last mode saved, the free squares as move squares
    /// (the five west of the attacker; east of him the opponent is next to every square).
    #[test]
    fn the_step_waits_with_the_free_squares() {
        let mut c = game(true);
        let mut e = Entry::new(StepId::HitAndRun);
        assert_eq!(run(&mut c, &mut e, None), (Flow::Continue, vec![]));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::HitAndRun, Some(TurnMode::Regular)));
        assert_eq!(e.p[SAVED], TurnMode::Kickoff as i16 + 1);
        assert_eq!(c.pos.move_squares.as_slice().len(), 5);
        assert!(c.pos.move_squares.get(Coord::new(9, 7)).is_some());
        assert!(c.pos.move_squares.get(Coord::new(11, 7)).is_none());
        // Waiting again changes nothing.
        let before = e;
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        assert_eq!(e, before);
    }

    /// `hit_and_run_command_sets_coordinate`,
    /// `selecting_coordinate_moves_player_and_clears_hit_and_run_mode`: the square: the player
    /// and the ball he stands on move, the skill is marked used, the
    /// turn mode and the saved last mode come back, the pick-up sequence follows.
    #[test]
    fn the_chosen_square_moves_the_player() {
        let mut c = game(true);
        c.pos.g.ball = Coord::new(10, 7);
        let mut e = Entry::new(StepId::HitAndRun);
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        let (flow, pushed) = run(&mut c, &mut e, Some(Action::new(act::HIT_AND_RUN, Coord::new(9, 6).pack(), 0)));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, vec![StepId::PickUp, StepId::GotoLabel, StepId::CatchScatterThrowIn, StepId::NextStep]);
        assert_eq!((c.pos.board.coord(ATT), c.pos.g.ball), (Coord::new(9, 6), Coord::new(9, 6)));
        assert!(c.pos.acting.used_skills.has(SkillId::HitAndRun));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
        assert_eq!(e.p[SAVED], 0);
    }

    /// CLIENT_END_TURN in the wait: the reset and the next step.
    #[test]
    fn the_end_of_the_turn_in_the_wait() {
        let mut c = game(true);
        let mut e = Entry::new(StepId::HitAndRun);
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::END_TURN, 0, 0))), (Flow::Next, vec![]));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
    }

    #[test]
    fn the_turn_mode_names_follow_the_enum() {
        assert_eq!(TURN_MODE_NAMES.len(), TurnMode::COUNT);
        assert_eq!(TURN_MODE_NAMES[TurnMode::HitAndRun as usize], "hitAndRun");
        assert_eq!(TURN_MODE_NAMES[TurnMode::DumpOffPassBlock as usize], "dumpOffPassBlock");
    }
}
