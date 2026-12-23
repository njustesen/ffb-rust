//! bb2025 `StepSetup`: `ffb-engine/src/step/bb2025/kickoff/step_setup.rs`, with
//! `UtilServerSetup::setup_player` (`util/util_server_setup.rs`), the setup check of the bb2025
//! `SetupMechanic` (`mechanic/bb2025/setup_mechanic.rs`, [`check_setup`]) and
//! `UtilBox::refresh_boxes` (`Board::refresh_boxes`).
//!
//! Ported whole. The step waits while the setup is not ended (a team without players ends it at
//! once). `act::PLACE_PLAYER` places a player of the playing team (a box square sends it to the
//! reserves; a taken square or the other team's player changes nothing) and waits again;
//! `act::CONFIRM_SETUP` ends the setup; any other command changes nothing and runs the step.
//! An ended setup is checked: a valid one hands the play to the other team, clears its
//! TURN_STARTED and FIRST_TURN_AFTER_KICKOFF, tidies the boxes and goes on, the first of a
//! kick-off (`!setup_offense`) after pushing the two BEFORE_SETUP inducement sequences; an
//! invalid one waits again.
//!
//! Not state, left out: the DING sound, the setup-error dialog.
//!
//! The engine step also stores a GOTO_LABEL_ON_END (for the other editions' classes that share
//! the struct); the bb2025 step never reads it and its JSON does not carry it, so it is not
//! held here.
//!
//! Payload: `end_setup` (JSON `endKickoff`).

use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::TurnMode;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, RESERVE, STANDING};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{td, Position};
use crate::steps::init_inducement::{inducement, phase};
use crate::steps::Field;

pub const END_SETUP: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("endKickoff", END_SETUP)];
pub const UNSET: &[&str] = &[];

/// `FieldCoordinateBounds::is_in_bounds` for the bounds (x0, y0)..=(x1, y1).
const fn within(c: Coord, x0: i8, y0: i8, x1: i8, y1: i8) -> bool {
    c.x >= x0 && c.y >= y0 && c.x <= x1 && c.y <= y1
}

/// bb2025 `SetupMechanic::check_setup_with_swarmers`: whether the team's setup is legal.
/// (`check_setup` is this with no additional swarmers.)
pub fn check_setup(pos: &Position, home_team: bool, additional_swarmers: i32) -> bool {
    let mut swarmers_on_field = 0i32;
    let mut players_on_field = 0i32;
    let mut players_in_upper_wide_zone = 0i32;
    let mut players_in_lower_wide_zone = 0i32;
    let mut players_on_los = 0i32;
    let mut available_players = 0i32;
    let mut must_field_captain = false;
    // The team's list; a slot without a player has no state and no coordinate and counts
    // nowhere.
    let base = if home_team { 0 } else { TEAM_SLOTS };
    let mut i = 0;
    while i < TEAM_SLOTS {
        let s = (base + i) as Slot;
        i += 1;
        let p = &pos.players[s as usize];
        let state = pos.board.state(s);
        let coord = pos.board.coord(s);
        if state.is_some_and(|st| st.can_be_set_up_next_drive()) && !p.has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN) {
            available_players += 1;
        }
        if coord.is_none() {
            continue;
        }
        // HALF_HOME / HALF_AWAY
        let in_half = if home_team { within(coord, 0, 0, 12, 14) } else { within(coord, 13, 0, 25, 14) };
        if in_half {
            if p.lineman {
                swarmers_on_field += 1;
            } else {
                players_on_field += 1;
            }
        }
        // UPPER_WIDE_ZONE_*
        if if home_team { within(coord, 0, 0, 12, 3) } else { within(coord, 13, 0, 25, 3) } {
            players_in_upper_wide_zone += 1;
        }
        // LOWER_WIDE_ZONE_*
        if if home_team { within(coord, 0, 11, 12, 14) } else { within(coord, 13, 11, 25, 14) } {
            players_in_lower_wide_zone += 1;
        }
        // LOS_*
        if if home_team { within(coord, 12, 4, 12, 10) } else { within(coord, 13, 4, 13, 10) } {
            players_on_los += 1;
        }
        // The Team Captain (`needsToBeSetUp`) in the reserves.
        if p.has_prop(prop::NEEDS_TO_BE_SET_UP) && state.map_or(0, |st| st.base()) == RESERVE {
            must_field_captain = true;
        }
    }
    let max_players_on_field = pos.g.max_players_on_field as i32;
    let all_players_on_field = players_on_field + swarmers_on_field;
    let mut valid = true;
    if all_players_on_field > max_players_on_field + additional_swarmers || players_on_field > max_players_on_field {
        valid = false;
    }
    if all_players_on_field < max_players_on_field
        && (available_players >= max_players_on_field || all_players_on_field < available_players)
    {
        valid = false;
    }
    let max_players_in_wide_zone = pos.g.max_players_in_wide_zone as i32;
    if players_in_lower_wide_zone > max_players_in_wide_zone || players_in_upper_wide_zone > max_players_in_wide_zone {
        valid = false;
    }
    let min_players_on_los = pos.g.min_players_on_los as i32;
    if players_on_los < min_players_on_los && (available_players >= min_players_on_los || players_on_los < available_players) {
        valid = false;
    }
    if must_field_captain {
        valid = false;
    }
    valid
}

/// `UtilServerSetup::setup_player`: `coordinate` is the command's (home-side) square.
pub fn setup_player(pos: &mut Position, slot: Slot, coordinate: Coord) {
    // The player exists (a slot of the game) and must belong to the playing team.
    if slot == NO_SLOT || is_home_slot(slot) != pos.g.home_playing {
        return;
    }
    let mapped = if is_home_slot(slot) { coordinate } else { coordinate.transform() };
    if pos.board.player_at(mapped) != NO_SLOT {
        return;
    }
    let old_coordinate = pos.board.coord(slot);
    let old_state = pos.board.state(slot).unwrap_or(PState(STANDING));
    let new_state = if mapped.is_box() {
        old_state.change_base(RESERVE)
    } else if pos.g.turn_mode == TurnMode::QuickSnap && old_coordinate != mapped {
        old_state.change_base(STANDING).change_active(false)
    } else {
        old_state.change_base(STANDING).change_active(true)
    };
    pos.board.set_state(slot, new_state);
    pos.board.set_coord(slot, mapped);
}

/// `execute_step`.
fn execute(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    loop {
        if e.p[END_SETUP] == 0 {
            // A team without players: the setup ends without a command.
            if pos.g.team_players[!pos.g.home_playing as usize] == 0 {
                e.p[END_SETUP] = 1;
                continue;
            }
            return Flow::Continue;
        }
        if !check_setup(pos, pos.g.home_playing, 0) {
            // The coach tries again.
            e.p[END_SETUP] = 0;
            continue;
        }
        pos.g.home_playing = !pos.g.home_playing;
        let t = pos.active_turn();
        t.set_flag(td::TURN_STARTED, false);
        t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
        pos.board.refresh_boxes();
        if !pos.g.setup_offense {
            pos.g.setup_offense = true;
            inducement(fx, phase::BEFORE_SETUP, pos.g.home_playing, false);
            inducement(fx, phase::BEFORE_SETUP, !pos.g.home_playing, false);
            // `end_setup` stays set here, as in the engine; the step is done.
            return Flow::Next;
        }
        e.p[END_SETUP] = 0;
        return Flow::Next;
    }
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(&mut ctx.pos, e, fx)
}

/// `handle_command`: CONFIRM_SETUP and PLACE_PLAYER; every other command only runs the step.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::CONFIRM_SETUP => e.p[END_SETUP] = 1,
        act::PLACE_PLAYER => {
            let slot = if a.a == crate::steps::NO_PLAYER { NO_SLOT } else { a.a as Slot };
            setup_player(&mut ctx.pos, slot, Coord::unpack(a.b));
        }
        _ => {}
    }
    execute(&mut ctx.pos, e, fx)
}

/// `set_parameter`: GOTO_LABEL_ON_END is taken (not consumed) into a field the bb2025 step
/// never reads and its JSON does not carry; nothing is held here.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::{Path, RSV_AWAY_X, RSV_HOME_X};
    use crate::pstate::{BIT_ACTIVE, KNOCKED_OUT};
    use crate::state::{PlayerData, SkillSet};
    use crate::props::PropSet;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::Setup)
    }

    fn confirm(c: &mut Ctx<SeededDice>, e: &mut Entry, fx: &mut Fx) -> Flow {
        command(c, e, &Action::new(act::CONFIRM_SETUP, 0, 0), fx)
    }

    fn place(c: &mut Ctx<SeededDice>, e: &mut Entry, slot: Slot, sq: Coord) -> Flow {
        command(c, e, &Action::new(act::PLACE_PLAYER, slot as i16, sq.pack()), &mut Fx::new())
    }

    /// `n` reserves of a team in its box.
    fn reserves(c: &mut Ctx<SeededDice>, home: bool, n: usize) {
        let (base, x) = if home { (0, RSV_HOME_X) } else { (TEAM_SLOTS, RSV_AWAY_X) };
        for i in 0..n {
            c.pos.board.set_coord((base + i) as Slot, Coord::new(x, i as i8));
            c.pos.board.set_state((base + i) as Slot, PState(RESERVE));
        }
        c.pos.g.team_players[!home as usize] = n as u8;
    }

    /// Eleven legal squares of the home side: three on the line, eight behind.
    const ELEVEN: [(i8, i8); 11] =
        [(12, 6), (12, 7), (12, 8), (5, 4), (5, 5), (5, 6), (5, 7), (5, 8), (5, 9), (5, 10), (4, 7)];

    /// step_setup.rs `start_with_no_players_auto_advances`, `confirm_setup_action_returns_next_step`,
    /// `confirm_setup_flips_home_playing`.
    #[test]
    fn a_team_without_players_goes_on_and_hands_the_play_over() {
        let mut c = ctx();
        c.pos.g.setup_offense = true;
        c.pos.turn[1].flags = td::TURN_STARTED | td::FIRST_TURN_AFTER_KICKOFF | td::BLITZ_USED;
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.home_playing);
        assert_eq!(c.pos.turn[1].flags, td::BLITZ_USED);
        assert_eq!(e.p[END_SETUP], 0);
        let mut c = ctx();
        c.pos.g.setup_offense = true;
        assert_eq!(confirm(&mut c, &mut step(), &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.home_playing);
    }

    /// step_setup.rs `place_player_action_returns_cont_without_advancing`; util_server_setup.rs
    /// `setup_player_places_home_player_at_coordinate`, `setup_player_box_coordinate_sets_reserve`,
    /// `setup_player_occupied_square_is_rejected`, `setup_player_wrong_team_is_rejected`.
    #[test]
    fn placing_a_player_waits_again() {
        let mut c = ctx();
        reserves(&mut c, true, 2);
        reserves(&mut c, false, 1);
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(place(&mut c, &mut e, 0, Coord::new(5, 7)), Flow::Continue);
        assert_eq!(c.pos.board.coord(0), Coord::new(5, 7));
        assert_eq!(c.pos.board.state(0), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(c.pos.board.player_at(Coord::new(5, 7)), 0);
        // a taken square
        assert_eq!(place(&mut c, &mut e, 1, Coord::new(5, 7)), Flow::Continue);
        assert_eq!(c.pos.board.coord(1), Coord::new(RSV_HOME_X, 1));
        assert_eq!(c.pos.board.state(1), Some(PState(RESERVE)));
        // the other team's player
        assert_eq!(place(&mut c, &mut e, 32, Coord::new(6, 7)), Flow::Continue);
        assert_eq!(c.pos.board.coord(32), Coord::new(RSV_AWAY_X, 0));
        // back to the box: RESERVE, the flags dropped
        assert_eq!(place(&mut c, &mut e, 0, Coord::new(RSV_HOME_X, 5)), Flow::Continue);
        assert_eq!(c.pos.board.coord(0), Coord::new(RSV_HOME_X, 5));
        assert_eq!(c.pos.board.state(0), Some(PState(RESERVE)));
        assert_eq!(e.p[END_SETUP], 0);
        c.pos.board.check().unwrap();
    }

    /// Java `UtilServerSetup.setupPlayer`: the away team's square is mirrored; a player without
    /// a state entry is taken as STANDING.
    #[test]
    fn an_away_player_goes_to_the_mirrored_square() {
        let mut c = ctx();
        c.pos.g.home_playing = false;
        c.pos.g.team_players = [0, 1];
        let mut e = step();
        assert_eq!(place(&mut c, &mut e, 32, Coord::new(12, 7)), Flow::Continue);
        assert_eq!(c.pos.board.coord(32), Coord::new(13, 7));
        assert_eq!(c.pos.board.state(32), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(place(&mut c, &mut e, 32, Coord::new(RSV_HOME_X, 0)), Flow::Continue);
        assert_eq!(c.pos.board.coord(32), Coord::new(RSV_AWAY_X, 0));
        assert_eq!(c.pos.board.state(32), Some(PState(RESERVE)));
    }

    /// util_server_setup.rs `setup_player_quick_snap_changed_coord_active_false`.
    #[test]
    fn a_quick_snap_move_leaves_the_player_inactive() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::QuickSnap;
        c.pos.board.set_coord(0, Coord::new(5, 5));
        c.pos.board.set_state(0, PState(STANDING | BIT_ACTIVE));
        setup_player(&mut c.pos, 0, Coord::new(6, 5));
        assert_eq!(c.pos.board.coord(0), Coord::new(6, 5));
        assert_eq!(c.pos.board.state(0), Some(PState(STANDING)));
    }

    /// step_setup.rs `first_offense_setup_sets_setup_offense_flag`,
    /// `first_offense_setup_pushes_two_inducement_sequences`, `subsequent_offense_setup_no_sequence_push`.
    #[test]
    fn the_first_setup_of_a_kick_off_pushes_the_two_inducement_sequences() {
        use crate::steps::init_inducement as ii;
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(confirm(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.g.setup_offense);
        assert!(!c.pos.g.home_playing);
        let s = fx.pushed();
        assert_eq!(s.len(), 10);
        assert_eq!((s[0].step, s[5].step), (StepId::InitInducement, StepId::InitInducement));
        // the team now playing first, then the other
        assert_eq!((s[0].p[ii::HOME_TEAM], s[5].p[ii::HOME_TEAM]), (0, 1));
        assert_eq!(s[0].p[ii::PHASE], ii::phase_word(phase::BEFORE_SETUP as i32));
        assert_eq!(e.p[END_SETUP], 1);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(confirm(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty());
        assert!(c.pos.g.home_playing);
        assert_eq!(e.p[END_SETUP], 0);
    }

    /// Java `SetupMechanic.checkSetup`: eleven with three on the line pass; fewer than eleven
    /// with reserves left, two on the line, three in a wide zone fail; the coach is asked again
    /// and the other team does not set up yet.
    #[test]
    fn an_illegal_setup_waits_again() {
        let mut c = ctx();
        c.pos.g.setup_offense = true;
        reserves(&mut c, true, 12);
        let mut e = step();
        for (i, (x, y)) in ELEVEN.iter().enumerate().take(10) {
            assert_eq!(place(&mut c, &mut e, i as Slot, Coord::new(*x, *y)), Flow::Continue);
        }
        // ten on the field, two in reserve
        assert!(!check_setup(&c.pos, true, 0));
        assert_eq!(confirm(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert!(c.pos.g.home_playing);
        assert_eq!(e.p[END_SETUP], 0);
        place(&mut c, &mut e, 10, Coord::new(4, 7));
        assert!(check_setup(&c.pos, true, 0));
        // a twelfth player
        place(&mut c, &mut e, 11, Coord::new(3, 7));
        assert!(!check_setup(&c.pos, true, 0));
        place(&mut c, &mut e, 11, Coord::new(RSV_HOME_X, 9));
        // two on the line
        place(&mut c, &mut e, 0, Coord::new(6, 7));
        assert!(!check_setup(&c.pos, true, 0));
        place(&mut c, &mut e, 0, Coord::new(12, 6));
        assert!(check_setup(&c.pos, true, 0));
        // three in the upper wide zone
        for (slot, y) in [(3, 1), (4, 2), (5, 3)] {
            place(&mut c, &mut e, slot, Coord::new(7, y));
        }
        assert!(!check_setup(&c.pos, true, 0));
        place(&mut c, &mut e, 5, Coord::new(7, 5));
        assert!(check_setup(&c.pos, true, 0));
        // three in the lower wide zone
        for (slot, y) in [(6, 11), (7, 12), (8, 14)] {
            place(&mut c, &mut e, slot, Coord::new(8, y));
        }
        assert!(!check_setup(&c.pos, true, 0));
        place(&mut c, &mut e, 8, Coord::new(8, 10));
        assert!(check_setup(&c.pos, true, 0));
        // the legal setup ends: the boxes are tidied (the reserve of row 9 moves up)
        assert_eq!(confirm(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.home_playing);
        assert_eq!(c.pos.board.coord(11), Coord::new(RSV_HOME_X, 0));
        c.pos.board.check().unwrap();
    }

    /// Java `checkSetup`: a short team fields everyone it has; players that cannot be set up
    /// (knocked out) do not count as available; with fewer than three available all stand on
    /// the line.
    #[test]
    fn a_short_team_fields_all_it_has() {
        let mut c = ctx();
        reserves(&mut c, true, 4);
        c.pos.board.set_state(3, PState(KNOCKED_OUT));
        c.pos.board.set_coord(3, Coord::new(crate::geom::KO_HOME_X, 0));
        assert!(!check_setup(&c.pos, true, 0));
        for (slot, y) in [(0, 6), (1, 7)] {
            setup_player(&mut c.pos, slot, Coord::new(12, y));
        }
        assert!(!check_setup(&c.pos, true, 0), "one available player is in reserve");
        setup_player(&mut c.pos, 2, Coord::new(6, 7));
        assert!(!check_setup(&c.pos, true, 0), "two on the line, three available");
        setup_player(&mut c.pos, 2, Coord::new(12, 8));
        assert!(check_setup(&c.pos, true, 0));
        // the away team is counted on its own half
        assert!(check_setup(&c.pos, false, 0));
        reserves(&mut c, false, 1);
        assert!(!check_setup(&c.pos, false, 0));
        c.pos.g.home_playing = false;
        setup_player(&mut c.pos, 32, Coord::new(12, 7));
        assert_eq!(c.pos.board.coord(32), Coord::new(13, 7));
        assert!(check_setup(&c.pos, false, 0));
    }

    /// setup_mechanic.rs `linemen_beyond_the_cap_pass_only_with_the_swarming_allowance`.
    #[test]
    fn linemen_beyond_the_cap_pass_only_with_the_swarming_allowance() {
        let mut c = ctx();
        c.pos.g.max_players_on_field = 2;
        c.pos.g.min_players_on_los = 0;
        for (i, y) in [5, 6, 7].iter().enumerate() {
            c.pos.board.set_coord(i as Slot, Coord::new(5, *y));
            c.pos.board.set_state(i as Slot, PState(STANDING | BIT_ACTIVE));
            c.pos.players[i].lineman = true;
        }
        assert!(!check_setup(&c.pos, true, 0), "3 on field, cap 2");
        assert!(check_setup(&c.pos, true, 1), "the third is a swarmer");
        for p in &mut c.pos.players[..3] {
            p.lineman = false;
        }
        assert!(!check_setup(&c.pos, true, 1), "regulars cap at 2");
    }

    /// step_setup.rs `a_team_captain_in_reserves_fails_the_setup`; a Keen Player
    /// (`canJoinTeamIfLessThanEleven`) is not counted as available.
    #[test]
    fn a_team_captain_in_reserves_fails_the_setup() {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::TeamCaptain);
        let mut c = ctx();
        c.pos.g.setup_offense = true;
        c.pos.g.team_players = [1, 0];
        c.pos.players[0] = PlayerData::new([6, 3, 3, 4, 8], skills, SkillSet::EMPTY, PropSet::EMPTY);
        c.pos.board.set_state(0, PState(RESERVE));
        // without a coordinate the captain is not looked at, but is available and not fielded
        let mut e = step();
        assert_eq!(confirm(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert!(c.pos.g.home_playing);
        c.pos.board.set_coord(0, Coord::new(RSV_HOME_X, 0));
        c.pos.g.max_players_on_field = 0;
        c.pos.g.min_players_on_los = 0;
        assert!(!check_setup(&c.pos, true, 0), "the captain is in reserves");
        c.pos.players[0] = PlayerData::EMPTY;
        assert!(check_setup(&c.pos, true, 0));
        // a Keen Player in reserve does not make the team "available"
        let mut keen = PropSet::EMPTY;
        keen.0[prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN.0 as usize >> 6] |= 1u64 << (prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN.0 & 63);
        c.pos.g.max_players_on_field = 11;
        assert!(!check_setup(&c.pos, true, 0));
        c.pos.players[0] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, SkillSet::EMPTY, keen);
        assert!(check_setup(&c.pos, true, 0));
    }

    /// `set_parameter`: nothing is consumed and nothing held.
    #[test]
    fn no_parameter_changes_the_entry() {
        let mut e = step();
        let before = e;
        for key in [crate::enums::ParamKey::GotoLabelOnEnd, crate::enums::ParamKey::EndTurn] {
            assert_eq!(set_param(&mut e, &Param { key, v: 3 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }

    /// util_box.rs `refresh_boxes`: every box column is packed towards row 0 in row order.
    #[test]
    fn the_boxes_are_packed_in_row_order() {
        let mut c = ctx();
        for (slot, y) in [(0, 4), (1, 2), (2, 7)] {
            c.pos.board.set_coord(slot, Coord::new(RSV_HOME_X, y));
        }
        c.pos.board.set_coord(40, Coord::new(RSV_AWAY_X, 3));
        c.pos.board.set_coord(5, Coord::new(5, 5));
        c.pos.board.refresh_boxes();
        assert_eq!(
            [0, 1, 2, 40, 5].map(|s| c.pos.board.coord(s)),
            [Coord::new(RSV_HOME_X, 1), Coord::new(RSV_HOME_X, 0), Coord::new(RSV_HOME_X, 2), Coord::new(RSV_AWAY_X, 0), Coord::new(5, 5)]
        );
        c.pos.board.check().unwrap();
    }
}
