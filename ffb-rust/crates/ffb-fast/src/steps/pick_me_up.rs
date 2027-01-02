//! mixed `StepPickMeUp` (the BB2025 step): `ffb-engine/src/step/mixed/shared/step_pick_me_up.rs`.
//!
//! Ported, the whole step:
//!
//! 1. the first run: a touchdown or both teams on turn 8 skip the step (`first_run` stays);
//!    else the team that is not playing is searched for a player with tackle zones and
//!    canStandUpTeamMates and the prone team-mates on the pitch within three squares of it;
//!    nobody found: the next step; else the step waits on the player choice;
//! 2. the answer `act::PICK_ME_UP` (the players chosen, in the command's order): the chosen
//!    leave the step's set (an empty choice empties the set), then one d6 per chosen player in
//!    that order, 5 or more stands him up (the base STANDING, the other state bits kept; a
//!    player without a state only rolls); with players left the step waits again, else the
//!    next step;
//! 3. any other command: the next step (the engine step's `_ => next()`).
//!
//! The engine keeps the players in a list built from a hash set, whose order is not a rule (the
//! prompt's list has it; the rolls follow the command's order): the payload holds the set.
//!
//! Payload: FIRST_RUN, and the players to pick up as a bit set of the team that is not playing
//! (`FieldKind::PlayerSet`, two words). The engine step starts with FIRST_RUN true, so whoever
//! pushes the step natively uses [`entry`]. `playerIdsSelected` is emptied by the run that
//! reads it and is empty whenever the step waits.

use crate::board::{Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::StepId;
use crate::geom::{Coord, Path};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PRONE, STANDING};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::end_turn::check_touchdown;
use crate::steps::{Field, FieldKind};

pub const FIRST_RUN: usize = 0;
/// The players left to choose from: bit `slot % TEAM_SLOTS`, the low 16 bits here and the high
/// 16 in the next word.
pub const PLAYERS: usize = 1;

pub const FIELDS: &[Field] = &[Field::flag("firstRun", FIRST_RUN), Field::new("playerIds", PLAYERS, FieldKind::PlayerSet, 0)];
pub const UNSET: &[&str] = &["playerIdsSelected"];

/// `StepPickMeUp::new()`: `first_run` is true.
pub const fn entry() -> Entry {
    Entry::new(StepId::PickMeUp).with(FIRST_RUN, 1)
}

fn players(e: &Entry) -> u32 {
    e.p[PLAYERS] as u16 as u32 | (e.p[PLAYERS + 1] as u16 as u32) << 16
}

fn set_players(e: &mut Entry, bits: u32) {
    e.p[PLAYERS] = bits as u16 as i16;
    e.p[PLAYERS + 1] = (bits >> 16) as u16 as i16;
}

/// The players of an `act::PICK_ME_UP` command as `Action::path` carries them: one entry a
/// player in the command's order, the slot in `x`. `None` when they do not fit.
pub fn selection(slots: &[Slot]) -> Option<Path> {
    if slots.len() > Path::CAP {
        return None;
    }
    let mut sq = [Coord::NONE; Path::CAP];
    let mut i = 0;
    while i < slots.len() {
        sq[i] = Coord::new(slots[i] as i8, 0);
        i += 1;
    }
    Path::from_slice(&sq[..slots.len()])
}

/// The first run's search (after the touchdown and turn-8 tests): the prone team-mates on the
/// pitch within three squares of a player of the team that is not playing who has tackle zones
/// and canStandUpTeamMates, as the step's bit set. 0: the step passes and changes nothing (the
/// fast path of the end of a turn asks this, `fastpath::turn_end_players`).
pub(crate) fn eligible(pos: &crate::state::Position) -> u32 {
    // The team that is not playing.
    let base = if pos.g.home_playing { TEAM_SLOTS } else { 0 };
    let mut eligible = 0u32;
    let mut i = 0;
    while i < TEAM_SLOTS {
        let picker = (base + i) as Slot;
        i += 1;
        let Some(state) = pos.board.state(picker) else { continue };
        let coord = pos.board.coord(picker);
        if coord.is_none() || !state.has_tacklezones() || !pos.players[picker as usize].has_prop(prop::CAN_STAND_UP_TEAM_MATES) {
            continue;
        }
        let mut j = 0;
        while j < TEAM_SLOTS {
            let mate = (base + j) as Slot;
            j += 1;
            if mate == picker {
                continue;
            }
            let c = pos.board.coord(mate);
            let Some(s) = pos.board.state(mate) else { continue };
            if c.is_some() && !c.is_box() && s.base() == PRONE && coord.distance_in_steps(c) <= 3 {
                eligible |= 1 << (j - 1);
            }
        }
    }
    eligible
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    if check_touchdown(pos, true) || (pos.turn[0].turn_nr == 8 && pos.turn[1].turn_nr == 8) {
        return Flow::Next;
    }
    let eligible = eligible(pos);
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    e.p[FIRST_RUN] = 0;
    set_players(e, eligible);
    if eligible == 0 {
        return Flow::Next;
    }
    // The player-choice prompt.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
    }
    Flow::Continue
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
    if a.kind != act::PICK_ME_UP {
        return Flow::Next;
    }
    let chosen = a.path;
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let base = if ctx.pos.g.home_playing { TEAM_SLOTS } else { 0 };
    let mut left = players(e);
    if chosen.is_empty() {
        left = 0;
    } else {
        for c in chosen.as_slice() {
            let s = c.x as usize;
            if s >= base && s < base + TEAM_SLOTS {
                left &= !(1 << (s - base));
            }
        }
    }
    set_players(e, left);
    // The run after the answer: a d6 per chosen player, in the command's order.
    for c in chosen.as_slice() {
        let slot = c.x as Slot;
        let roll = ctx.dice.d6(RollKind::Other);
        if roll >= 5 && slot != NO_SLOT {
            if let Some(state) = ctx.pos.board.state(slot) {
                ctx.pos.board.set_state(slot, state.change_base(STANDING));
            }
        }
        // `ReportPickMeUp(player, roll, success)`.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::PickMeUp { slot, roll: roll as i8, ok: roll >= 5 });
        }
    }
    if left == 0 {
        Flow::Next
    } else {
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
        }
        Flow::Continue
    }
}

/// `set_parameter`: the engine step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::SkillId;
    use crate::geom::{Coord, Path, FIELD_WIDTH};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_CONFUSED, STANDING, STUNNED};
    use crate::state::{PlayerData, Position, SkillSet};

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn place(c: &mut Ctx<SeededDice>, slot: Slot, x: i8, y: i8, state: u32) {
        c.pos.board.set_coord(slot, Coord::new(x, y));
        c.pos.board.set_state(slot, PState(state));
    }

    /// A Pick-me-up player of the away team (home plays) at (10, 7).
    fn picker(c: &mut Ctx<SeededDice>, slot: Slot, state: u32) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::PickMeUp);
        c.pos.players[slot as usize] = PlayerData::new([0; 5], skills, PropSet::EMPTY);
        assert!(c.pos.players[slot as usize].has_prop(prop::CAN_STAND_UP_TEAM_MATES));
        place(c, slot, 10, 7, state);
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let calls = c.dice.calls;
        let mut e = entry();
        let flow = start(c, &mut e, &mut Fx::new());
        assert_eq!(c.dice.calls, calls);
        if flow == Flow::Next && !(c.pos.turn[0].turn_nr == 8 || check_touchdown(&c.pos, true)) {
            assert_eq!(e.p[FIRST_RUN], 0);
        }
        flow
    }

    /// step_pick_me_up.rs `start_returns_next_when_no_eligible_players`, `first_run_false_after_start`.
    #[test]
    fn nobody_to_pick_up_goes_on() {
        let mut c = ctx();
        assert_eq!(run(&mut c), Flow::Next);
        // A picker with nobody prone near it; a prone team-mate four squares away; a stunned
        // one next to it; a prone opponent next to it.
        picker(&mut c, 40, STANDING);
        place(&mut c, 41, 14, 7, PRONE);
        place(&mut c, 42, 11, 7, STUNNED);
        place(&mut c, 3, 9, 7, PRONE);
        assert_eq!(run(&mut c), Flow::Next);
        // A picker without tackle zones, and one of the playing team.
        let mut c = ctx();
        picker(&mut c, 40, STANDING | BIT_CONFUSED);
        place(&mut c, 41, 11, 7, PRONE);
        assert_eq!(run(&mut c), Flow::Next);
        let mut c = ctx();
        picker(&mut c, 2, STANDING);
        place(&mut c, 3, 11, 7, PRONE);
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// step_pick_me_up.rs `eligible_players_emit_player_choice_prompt_not_bare_cont`: the step
    /// waits with the prone team-mates within three squares as its set.
    #[test]
    fn a_prone_team_mate_within_three_squares_is_asked_for() {
        let mut c = ctx();
        picker(&mut c, 40, STANDING);
        place(&mut c, 41, 13, 10, PRONE);
        place(&mut c, 50, 8, 6, PRONE);
        place(&mut c, 51, 14, 7, PRONE);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[FIRST_RUN], players(&e)), (0, 1 << 9 | 1 << 18));
        assert_eq!(c.dice.calls, 0);
    }

    /// step_pick_me_up.rs `handle_command` and `interpret_pick_me_up_threshold`: one d6 per
    /// chosen player in the command's order, 5+ stands him up with his other bits kept; the
    /// chosen leave the set; with players left the step waits again.
    #[test]
    fn the_chosen_players_roll_in_the_commands_order() {
        use crate::pstate::BIT_ACTIVE;
        for seed in 0..40 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            picker(&mut c, 40, STANDING);
            place(&mut c, 41, 11, 7, PRONE | BIT_ACTIVE);
            place(&mut c, 42, 9, 7, PRONE);
            place(&mut c, 43, 10, 8, PRONE);
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(players(&e), 0b1110 << 8);
            let mut want = SeededDice::new(seed);
            let (r1, r2) = (want.d6(RollKind::Other), want.d6(RollKind::Other));
            // 43 first, then 41; 42 is left: the step waits again.
            let a = Action { path: selection(&[43, 41]).unwrap(), ..Action::new(act::PICK_ME_UP, 0, 0) };
            assert_eq!(command(&mut c, &mut e, &a, &mut Fx::new()), Flow::Continue);
            assert_eq!(players(&e), 1 << 10);
            assert_eq!(c.dice.calls, 2);
            let base = |s: Slot| c.pos.board.state(s).unwrap().0;
            assert_eq!(base(43), if r1 >= 5 { STANDING } else { PRONE }, "seed {seed}");
            assert_eq!(base(41), if r2 >= 5 { STANDING | BIT_ACTIVE } else { PRONE | BIT_ACTIVE }, "seed {seed}");
            assert_eq!(base(42), PRONE);
            // The last one chosen: the next step.
            let r3 = want.d6(RollKind::Other);
            let a = Action { path: selection(&[42]).unwrap(), ..Action::new(act::PICK_ME_UP, 0, 0) };
            assert_eq!(command(&mut c, &mut e, &a, &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.board.state(42).unwrap().0, if r3 >= 5 { STANDING } else { PRONE });
            assert_eq!((players(&e), c.dice.calls), (0, 3));
        }
    }

    /// step_pick_me_up.rs `handle_command`: the empty choice empties the set and rolls nothing;
    /// any other command goes on without a roll.
    #[test]
    fn an_empty_choice_and_any_other_command_go_on() {
        for kind in [act::PICK_ME_UP, act::SELECT_NONE, act::SELECT_PLAYER, act::DECLINE_RE_ROLL] {
            let mut c = ctx();
            picker(&mut c, 40, STANDING);
            place(&mut c, 41, 11, 7, PRONE);
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(command(&mut c, &mut e, &Action::new(kind, 41, 0), &mut Fx::new()), Flow::Next);
            assert_eq!(c.dice.calls, 0);
            assert_eq!(c.pos.board.state(41).unwrap().0, PRONE);
        }
    }

    /// step_pick_me_up.rs `touchdown_condition_skips_pick_me_up`, `last_turn_skips_pick_me_up`:
    /// the step is skipped before the search, `first_run` stays.
    #[test]
    fn a_touchdown_or_the_last_turn_skips_the_search() {
        let mut c = ctx();
        picker(&mut c, 40, STANDING);
        place(&mut c, 41, 11, 7, PRONE);
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(e.p[FIRST_RUN], 1);
        c.pos.turn[1].turn_nr = 7;
        assert_eq!(run(&mut c), Flow::Continue);
        place(&mut c, 5, FIELD_WIDTH - 1, 7, STANDING);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
        assert_eq!(run(&mut c), Flow::Next);
    }
}
