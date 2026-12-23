//! mixed `StepPickMeUp` (the BB2025 step): `ffb-engine/src/step/mixed/shared/step_pick_me_up.rs`.
//!
//! Ported: the first run that finds nobody to pick up: a touchdown or both teams on turn 8
//! skip the step; else the team that is not playing is searched for a player with tackle zones
//! and canStandUpTeamMates and a prone team-mate on the pitch within three squares of it.
//! Unported: a team-mate found (the player-choice prompt, its answer, the d6 per chosen player).
//!
//! Payload: FIRST_RUN, for the stack comparison only. The engine step starts with it true, so
//! whoever pushes the step natively uses [`entry`]. `start` does not read it: a step that is
//! not in its first run and holds no players (the lists are `UNSET`) only goes on in the
//! engine, and here it either goes on as well or stops unported.

use crate::board::{Slot, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::StepId;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::end_turn::check_touchdown;
use crate::steps::Field;

pub const FIRST_RUN: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("firstRun", FIRST_RUN)];
pub const UNSET: &[&str] = &["playerIds", "playerIdsSelected"];

/// `StepPickMeUp::new()`: `first_run` is true.
pub const fn entry() -> Entry {
    Entry::new(StepId::PickMeUp).with(FIRST_RUN, 1)
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    if check_touchdown(pos, true) || (pos.turn[0].turn_nr == 8 && pos.turn[1].turn_nr == 8) {
        return Flow::Next;
    }
    // The team that is not playing.
    let base = if pos.g.home_playing { TEAM_SLOTS } else { 0 };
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
                // The player-choice prompt.
                return Flow::Unported;
            }
        }
    }
    e.p[FIRST_RUN] = 0;
    Flow::Next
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
        c.pos.players[slot as usize] = PlayerData::new([0; 5], skills, SkillSet::EMPTY, PropSet::EMPTY);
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

    /// step_pick_me_up.rs `eligible_players_emit_player_choice_prompt_not_bare_cont`: the prompt
    /// is not ported.
    #[test]
    fn a_prone_team_mate_within_three_squares_is_unported() {
        let mut c = ctx();
        picker(&mut c, 40, STANDING);
        place(&mut c, 41, 13, 10, PRONE);
        assert_eq!(run(&mut c), Flow::Unported);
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
        assert_eq!(run(&mut c), Flow::Unported);
        place(&mut c, 5, FIELD_WIDTH - 1, 7, STANDING);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
        assert_eq!(run(&mut c), Flow::Next);
    }
}
