//! bb2025 `StepRaidingParty`: `ffb-engine/src/step/bb2025/step_raiding_party.rs`, in full.
//!
//! No acting player, or one without an unused Raiding Party (his own set): the next step. The
//! end of the turn or of the action: the reset (below), GOTO_LABEL_ON_FAILURE. Without a chosen
//! team-mate (`find_players`: of the acting team, standing or the acting player himself, not
//! pinned, with tacklezones, within five steps, open, with a square to go to): none, the next
//! step; one, he is taken; more, the step waits (the RAIDING_PARTY player choice) with the
//! squares of all of them as move squares (`prepare_client_data`). With a team-mate and no
//! square: his squares (`find_squares`: a free pitch square next to him that is next to an
//! opponent); none, the next step; else the step waits with them. On the first wait the last
//! turn mode is saved in the step, the turn mode becomes the last one and then RAIDING_PARTY.
//! With both: the team-mate moves (the ball he stands on, not moving, goes with him), Raiding
//! Party is marked used (the activation's set and the player's own), the reset, and the
//! PickUp sequence of the moved player follows.
//!
//! The reset: in turn mode RAIDING_PARTY the turn mode goes back to the last one (itself when
//! there is none) and the saved mode becomes the last one again; the move squares are worked
//! out for the acting player. (The dice decorations and the reports are not carried.)
//!
//! Commands: the team-mate (`act::SELECT_PLAYER`; the empty choice resets and goes on), the
//! square (`act::RAIDING_PARTY_TARGET`), CLIENT_END_TURN; every other command reruns the step.
//!
//! Unported: a skill with `canMoveOpenTeamMate` other than Raiding Party, more move squares
//! than `MoveSquares` holds, the move squares `moves::update_move_squares` does not hold, a
//! failure label of none.
//!
//! Payload: the two flags, the two labels, the team-mate (slot + 1), the square (`Coord::pack`
//! + 1) and the saved turn mode (discriminant + 1); 0 = none for the last three. The engine's
//! MOVE_SQUARE_ARRAY is always empty.

use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey as K, SkillId, StepId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::STANDING;
use crate::rules::{act, Action, Ctx};
use crate::seq::{emit, Builder};
use crate::stack::Entry;
use crate::state::{ap, MoveSq, MoveSquares, Position};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::hit_and_run::TURN_MODE_NAMES;
use crate::steps::{Field, FieldKind};

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const FAILURE: usize = 1;
pub const SUCCESS: usize = 2;
/// `player_id`: slot + 1, 0 = none.
pub const PLAYER: usize = 3;
/// `coordinate`: `Coord::pack` + 1, 0 = none.
pub const COORD: usize = 4;
/// `saved_turn_mode`: discriminant + 1, 0 = none.
pub const SAVED: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::label("gotoLabelOnFailure", FAILURE),
    Field::label("gotoLabelOnSuccess", SUCCESS),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("fieldCoordinate", COORD, FieldKind::Coord, 0).plus_one(),
    Field::new("oldTurnMode", SAVED, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// The pitch squares next to `c`, in the engine's order (`adjacent_in_field`: columns from the
/// left, squares from the top); their number.
fn adjacent_in_field(c: Coord, out: &mut [Coord; 8]) -> usize {
    let mut n = 0;
    for dx in -1i8..=1 {
        for dy in -1i8..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let a = c.add(dx, dy);
            if a.is_on_pitch() {
                out[n] = a;
                n += 1;
            }
        }
    }
    n
}

/// `find_squares`: the free pitch squares next to the player that are next to a player of the
/// team that is not playing (whatever his state); their number.
fn find_squares(pos: &Position, slot: Slot, out: &mut [Coord; 8]) -> usize {
    let at = pos.board.coord(slot);
    if !at.is_some() {
        return 0;
    }
    let opponents_home = !pos.g.home_playing;
    let mut around = [Coord::NONE; 8];
    let k = adjacent_in_field(at, &mut around);
    let mut n = 0;
    for sq in &around[..k] {
        if pos.board.player_at(*sq) != NO_SLOT {
            continue;
        }
        let mut next = [Coord::NONE; 8];
        let m = adjacent_in_field(*sq, &mut next);
        if next[..m].iter().any(|a| {
            let s = pos.board.player_at(*a);
            s != NO_SLOT && is_home_slot(s) == opponents_home
        }) {
            out[n] = *sq;
            n += 1;
        }
    }
    n
}

/// `find_players`: the team-mates that can be moved, in team order, as a bit each (team slot).
/// The legal list's dialog rule reads it: the RAIDING_PARTY player choice offers them.
pub fn find_players(pos: &Position, acting: Slot) -> u32 {
    let actor_at = pos.board.coord(acting);
    if !actor_at.is_some() {
        return 0;
    }
    let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
    let opponents_home = !pos.g.home_playing;
    let mut found = 0u32;
    let mut i = 0;
    while i < TEAM_SLOTS {
        let s = (base + i) as Slot;
        i += 1;
        let tc = pos.board.coord(s);
        let Some(state) = pos.board.state(s) else { continue };
        if !tc.is_some() {
            continue;
        }
        if !(state.base() == STANDING || s == acting) || state.is_pinned() || !state.has_tacklezones() {
            continue;
        }
        if tc.distance_in_steps(actor_at) > 5 {
            continue;
        }
        // Open: no player of the other team with tacklezones next to him.
        let open = !tc.neighbours().iter().any(|a| {
            if !a.is_on_pitch() {
                return false;
            }
            let o = pos.board.player_at(*a);
            o != NO_SLOT && is_home_slot(o) == opponents_home && pos.board.state(o).is_some_and(|ps| ps.has_tacklezones())
        });
        let mut sq = [Coord::NONE; 8];
        if open && find_squares(pos, s, &mut sq) > 0 {
            found |= 1 << (s as usize - base);
        }
    }
    found
}

/// `prepare_client_data`: the squares as move squares (a square once), and on the first wait
/// the turn mode saved and switched. `false`: more squares than are held.
fn prepare_client_data(pos: &mut Position, e: &mut Entry, squares: &[Coord]) -> bool {
    let mut ms = MoveSquares::EMPTY;
    for c in squares {
        if ms.get(*c).is_none() {
            if ms.as_slice().len() == MoveSquares::CAP {
                return false;
            }
            ms.add(MoveSq { c: *c, dodge: 0, gfi: 0 });
        }
    }
    pos.move_squares = ms;
    if pos.g.turn_mode != TurnMode::RaidingParty {
        e.p[SAVED] = match pos.g.last_turn_mode {
            None => 0,
            Some(m) => m as i16 + 1,
        };
        pos.g.last_turn_mode = Some(pos.g.turn_mode);
        set_turn_mode(pos, TurnMode::RaidingParty);
    }
    true
}

/// `reset_state`, on `pos`; `false` for move squares that are not held.
fn reset_state(pos: &mut Position, e: &mut Entry) -> bool {
    if pos.g.turn_mode == TurnMode::RaidingParty {
        set_turn_mode(pos, pos.g.last_turn_mode.unwrap_or(pos.g.turn_mode));
        if e.p[SAVED] != 0 {
            pos.g.last_turn_mode = Some(TurnMode::from_u8(e.p[SAVED] as u8 - 1));
            e.p[SAVED] = 0;
        }
    }
    let jumping = pos.acting.flag(ap::JUMPING);
    crate::moves::update_move_squares(pos, jumping).is_ok()
}

/// `start` (`execute_step`), on copies: nothing changes when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let (mut pos, mut entry) = (ctx.pos, *e);
    let flow = execute(&mut pos, &mut entry, fx, &mut ctx.dice);
    if flow != Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    }
    flow
}

fn execute<D: Dice>(pos: &mut Position, e: &mut Entry, fx: &mut Fx, dice: &mut D) -> Flow {
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[acting as usize];
    if !p.has_skill(SkillId::RaidingParty) {
        if p.has_prop(prop::CAN_MOVE_OPEN_TEAM_MATE) {
            // (a, m37 round 6) Only Raiding Party carries `canMoveOpenTeamMate`, and the one
            // temporary property the fast core grants is Incorporeal's.
            debug_assert!(false, "canMoveOpenTeamMate without Raiding Party");
            return Flow::Unported;
        }
        return Flow::Next;
    }
    if pos.used[acting as usize].has(SkillId::RaidingParty) {
        return Flow::Next;
    }
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None || !reset_state(pos, e) {
            // (a) `seqs::raiding_party` pushes the failure label END_SELECTING, and
            // `update_move_squares` never errs.
            debug_assert!(false, "a Raiding Party step without its failure label");
            return Flow::Unported;
        }
        return Flow::Goto(failure);
    }
    if e.p[PLAYER] == 0 {
        let found = find_players(pos, acting);
        if found == 0 {
            return Flow::Next;
        }
        // `ReportSkillUse(acting, Raiding Party, true, MOVE_OPEN_TEAM_MATE)`.
        if D::RECORDS {
            dice.report(crate::report::Rep::SkillUse { slot: acting, skill: SkillId::RaidingParty, used: true, use_: crate::report::su::MOVE_OPEN_TEAM_MATE, null_skill: false });
        }
        let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
        if found.count_ones() == 1 {
            e.p[PLAYER] = (base + found.trailing_zeros() as usize) as i16 + 1;
        } else {
            let mut all = [Coord::NONE; 8 * TEAM_SLOTS];
            let mut n = 0;
            let mut i = 0;
            while i < TEAM_SLOTS {
                if found >> i & 1 != 0 {
                    let mut sq = [Coord::NONE; 8];
                    let k = find_squares(pos, (base + i) as Slot, &mut sq);
                    all[n..n + k].copy_from_slice(&sq[..k]);
                    n += k;
                }
                i += 1;
            }
            if !prepare_client_data(pos, e, &all[..n]) {
                return Flow::Unported;
            }
            // `DialogPlayerChoiceParameter(acting team, RAIDING_PARTY, ..)`, no timer stop.
            if D::RECORDS {
                crate::report::show_dialog(dice, crate::report::dialog_id::PLAYER_CHOICE, false);
            }
            return Flow::Continue;
        }
    }
    let mover = (e.p[PLAYER] - 1) as Slot;
    if e.p[COORD] == 0 {
        let mut sq = [Coord::NONE; 8];
        let k = find_squares(pos, mover, &mut sq);
        if k == 0 {
            return Flow::Next;
        }
        if !prepare_client_data(pos, e, &sq[..k]) {
            return Flow::Unported;
        }
        return Flow::Continue;
    }
    let dest = Coord::unpack(e.p[COORD] - 1);
    let from = pos.board.coord(mover);
    // `ReportRaidingParty(acting, mover, from.direction_to(dest))` before the move.
    if D::RECORDS {
        let dir = if from.is_some() && from != dest { crate::report::dir_code((dest.x - from.x) as i32, (dest.y - from.y) as i32) } else { 0 };
        dice.report(crate::report::Rep::RaidingParty { slot: acting, other: mover, dir });
    }
    if !pos.g.ball_moving && from.is_some() && from == pos.g.ball {
        pos.g.ball = dest;
    }
    pos.board.set_coord(mover, dest);
    pos.acting.used_skills.insert(SkillId::RaidingParty);
    pos.used[acting as usize].insert(SkillId::RaidingParty);
    if !reset_state(pos, e) {
        // (a) `update_move_squares` never errs.
        debug_assert!(false, "update_move_squares refused");
        return Flow::Unported;
    }
    let failure = Label::from_u8(e.p[FAILURE] as u8);
    let success = Label::from_u8(e.p[SUCCESS] as u8);
    if success == Label::None {
        pick_up(fx, mover, failure);
    } else {
        // (a) `seqs::raiding_party` pushes no success label.
        debug_assert!(false, "a Raiding Party step with a success label");
        return Flow::Unported;
    }
    Flow::Next
}

/// The sequence `execute_step` pushes after the move, without a success label: PICK_UP of the
/// moved player (failure SCATTER_BALL), a jump to NEXT, CATCH_SCATTER_THROW_IN (SCATTER_BALL), a
/// jump to the failure label, NEXT_STEP_AND_REPEAT (NEXT).
pub fn pick_up(fx: &mut Fx, mover: Slot, failure: Label) {
    static T: crate::seq::Template = crate::seq::Template::new();
    emit(fx, &T, |seq| pick_up_build(seq, mover, failure));
}

pub(crate) fn pick_up_build(seq: &mut Builder, mover: Slot, failure: Label) {
    seq.var(StepId::PickUp, &[(K::GotoLabelOnFailure, Label::SCATTER_BALL as i32), (K::ThrownPlayerId, mover as i32)]);
    seq.jump(Label::NEXT);
    seq.add_labelled(StepId::CatchScatterThrowIn, Label::SCATTER_BALL, &[]);
    seq.var(StepId::GotoLabel, &[(K::GotoLabel, failure as i32)]);
    seq.add_labelled(StepId::NextStepAndRepeat, Label::NEXT, &[]);
}

/// `handle_command`: the team-mate (the empty choice resets and goes on), the square, or the end
/// of the turn; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::SELECT_NONE => {
            let (mut pos, mut entry) = (ctx.pos, *e);
            if !reset_state(&mut pos, &mut entry) {
                return Flow::Unported;
            }
            (ctx.pos, *e) = (pos, entry);
            // `ReportSkillUse(acting, Raiding Party, false, MOVE_OPEN_TEAM_MATE)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: ctx.pos.acting.slot, skill: SkillId::RaidingParty, used: false, use_: crate::report::su::MOVE_OPEN_TEAM_MATE, null_skill: false });
            }
            return Flow::Next;
        }
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a as usize >= crate::board::SLOTS {
                return Flow::Unported;
            }
            e.p[PLAYER] = a.a + 1;
        }
        act::RAIDING_PARTY_TARGET => e.p[COORD] = a.a + 1,
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: stored, nothing consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        K::EndTurn | K::EndPlayerAction => {
            let bit = if p.key == K::EndTurn { F_END_TURN } else { F_END_PLAYER_ACTION };
            e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        }
        K::GotoLabelOnFailure => e.p[FAILURE] = p.v as i16,
        K::GotoLabelOnSuccess => e.p[SUCCESS] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE};
    use crate::state::{PlayerData, SkillSet};

    const ACT: Slot = 0;
    const MATE: Slot = 1;
    const MATE2: Slot = 2;
    const OPP: Slot = 40;

    fn standing(pos: &mut Position, s: Slot, c: Coord) {
        pos.board.set_coord(s, c);
        pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    /// After `make_game_rp` of the engine's tests: the raider at (10,7) with the skill, a
    /// team-mate at (5,5), an opponent at (7,5) two squares east of him.
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.last_turn_mode = Some(TurnMode::Kickoff);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::RaidingParty);
        pos.players[ACT as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
        standing(&mut pos, ACT, Coord::new(10, 7));
        standing(&mut pos, MATE, Coord::new(5, 5));
        standing(&mut pos, OPP, Coord::new(7, 5));
        pos.acting.slot = ACT;
        pos.acting.action = Some(crate::enums::PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::RaidingParty);
        set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        e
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

    /// `no_skill_returns_next_step`, `with_skill_returns_next_step_stub` (no team-mate can be
    /// moved): no acting player, no skill, the skill used, or nobody to move.
    #[test]
    fn without_the_skill_it_goes_on() {
        let mut c = game();
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.players[ACT as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.used[ACT as usize].insert(SkillId::RaidingParty);
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_coord(OPP, Coord::new(20, 10));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
    }

    /// `end_turn_goes_to_label`, `set_parameter_wiring`: the reset and the failure label.
    #[test]
    fn the_end_goes_to_the_failure_label() {
        for key in [K::EndTurn, K::EndPlayerAction] {
            let mut c = game();
            let mut e = entry();
            set_param(&mut e, &Param { key, v: 1 });
            assert_eq!(run(&mut c, &mut e, None), (Flow::Goto(Label::END_SELECTING), vec![]));
        }
    }

    /// After the engine's `execute_step` (findPlayers, findSquares, prepareClientData): the one
    /// team-mate is taken, the step waits with his squares next to the opponent (turn mode RAIDING_PARTY,
    /// the last mode saved). The raider himself is open but has no square.
    #[test]
    fn one_team_mate_is_taken_and_his_squares_offered() {
        let mut c = game();
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), (Flow::Continue, vec![]));
        assert_eq!(e.p[PLAYER], MATE as i16 + 1);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::RaidingParty, Some(TurnMode::Regular)));
        assert_eq!(e.p[SAVED], TurnMode::Kickoff as i16 + 1);
        // (6,4), (6,5), (6,6) are next to the opponent at (7,5).
        let mut got: Vec<_> = c.pos.move_squares.as_slice().iter().map(|m| m.c).collect();
        got.sort_by_key(|c| (c.x, c.y));
        assert_eq!(got, vec![Coord::new(6, 4), Coord::new(6, 5), Coord::new(6, 6)]);
    }

    /// The square: the team-mate and the ball he stands on move, the skill is marked used in
    /// both sets, the turn mode comes back, the PickUp sequence of the moved player follows.
    #[test]
    fn the_square_moves_the_team_mate() {
        let mut c = game();
        c.pos.g.ball = Coord::new(5, 5);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        let (flow, pushed) = run(&mut c, &mut e, Some(Action::new(act::RAIDING_PARTY_TARGET, Coord::new(6, 5).pack(), 0)));
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            pushed,
            vec![StepId::PickUp, StepId::GotoLabel, StepId::CatchScatterThrowIn, StepId::GotoLabel, StepId::NextStepAndRepeat]
        );
        assert_eq!((c.pos.board.coord(MATE), c.pos.g.ball), (Coord::new(6, 5), Coord::new(6, 5)));
        assert!(c.pos.acting.used_skills.has(SkillId::RaidingParty) && c.pos.used[ACT as usize].has(SkillId::RaidingParty));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
    }

    /// `cancel_selection_adds_skill_use_false_report`, `cancel_selection_skill_use_is_false`
    /// (the report is not carried): two team-mates: the step waits for the choice with the
    /// squares of both; the empty choice resets and goes on.
    #[test]
    fn two_team_mates_wait_for_the_choice() {
        let mut c = game();
        standing(&mut c.pos, MATE2, Coord::new(8, 3));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None).0, Flow::Continue);
        assert_eq!(e.p[PLAYER], 0);
        // (6,4), (6,5), (6,6) of the first, (7,4), (8,4) of the second.
        assert_eq!(c.pos.move_squares.as_slice().len(), 3 + 2);
        let (flow, _) = run(&mut c, &mut e, Some(Action::new(act::SELECT_PLAYER, MATE2 as i16, 0)));
        assert_eq!(flow, Flow::Continue);
        assert_eq!(c.pos.move_squares.as_slice().len(), 2);
        let mut c2 = game();
        standing(&mut c2.pos, MATE2, Coord::new(8, 3));
        let mut e = entry();
        assert_eq!(run(&mut c2, &mut e, None).0, Flow::Continue);
        assert_eq!(run(&mut c2, &mut e, Some(Action::new(act::SELECT_NONE, 0, 0))).0, Flow::Next);
        assert_eq!(c2.pos.g.turn_mode, TurnMode::Regular);
    }

    /// `find_players`: a prone team-mate, one marked by the opponent and one six steps away are
    /// not taken.
    #[test]
    fn closed_or_far_team_mates_are_not_taken() {
        let mut c = game();
        c.pos.board.set_state(MATE, PState(PRONE | BIT_ACTIVE));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_coord(MATE, Coord::new(6, 5));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
        let mut c = game();
        c.pos.board.set_coord(MATE, Coord::new(4, 5));
        c.pos.board.set_coord(OPP, Coord::new(3, 7));
        assert_eq!(run(&mut c, &mut entry(), None).0, Flow::Next);
    }
}
