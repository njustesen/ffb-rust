//! bb2025 `StepInitPassing`: `ffb-engine/src/step/mixed/pass/step_init_passing.rs`, the first
//! step of the Pass sequence.
//!
//! Ported: `execute_step` for a thrower that passes or hands the ball over: the target square
//! the sequence was built with (the pass coordinate, the catcher on it, the acting player as
//! the thrower), the catcher taken from the pass coordinate when none was handed in, the end
//! of the turn or of the action, the Blood Lust exit, the hand-over, the pass in range, and
//! the turn that ends when nothing fits (a pass out of range).
//!
//! Unported, each at its branch: a target while the defender dumps off; no thrower or no
//! thrower action (the engine step waits for a command); the throws that are not PASS or
//! HAND_OVER (bombs, Hail Mary, dump-off); every command.
//!
//! Payload: the label to go to at the end, the catcher (slot + 1), the two flags, and the
//! target square of the sequence (`Coord::pack` + 1; the engine step does not save it, and the
//! step takes it when it runs).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::passing::pass_distance;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, td};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_END: usize = 0;
/// `catcher_id`: slot + 1, 0 = none.
pub const CATCHER: usize = 1;
pub const FLAGS: usize = 2;
/// `target_coordinate`: `Coord::pack` + 1, 0 = none.
pub const TARGET: usize = 3;

pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // `Driver::apply_effects`: pushing a sequence that holds a Pass step makes a new pass
    // state. This step is the first of that sequence and runs right after the push; it runs
    // once (it never waits here: every command is unported).
    pos.g.pass_skill_used = false;
    pos.g.pass_result = crate::state::pass_result::NONE;
    pos.g.interceptor = crate::board::NO_SLOT;
    pos.g.interceptor_chosen = false;
    pos.g.pass_old_turn_mode = None;
    if e.p[TARGET] != 0 {
        let target = Coord::unpack(e.p[TARGET] - 1);
        e.p[TARGET] = 0;
        pos.g.pass_coordinate = target;
        let catcher = pos.board.player_at(target);
        e.p[CATCHER] = if catcher == NO_SLOT { 0 } else { catcher as i16 + 1 };
        // The dump-off makes the defender the thrower; that throw is not ported.
        if pos.g.defender != NO_SLOT && pos.g.defender_action == Some(PlayerAction::DumpOff) {
            return Flow::Unported;
        }
        pos.g.thrower = pos.acting.slot;
        pos.g.thrower_action = pos.acting.action;
    }
    let thrower = pos.g.thrower;
    if e.p[CATCHER] == 0 && matches!(pos.g.thrower_action, Some(PlayerAction::HandOver) | Some(PlayerAction::Pass)) {
        let at = pos.g.pass_coordinate;
        let on_square = if at.is_some() { pos.board.player_at(at) } else { NO_SLOT };
        // Never the thrower itself.
        if on_square != NO_SLOT && on_square != thrower {
            e.p[CATCHER] = on_square as i16 + 1;
        }
    }
    // The engine step waits for a command.
    let Some(action) = pos.g.thrower_action else {
        return Flow::Unported;
    };
    if thrower == NO_SLOT {
        return Flow::Unported;
    }
    if !matches!(action, PlayerAction::Pass | PlayerAction::HandOver) {
        return Flow::Unported;
    }
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    let catcher = e.p[CATCHER];
    if catcher != 0 {
        fx.publish(ParamKey::CatcherId, (catcher - 1) as i32);
    }
    if e.p[FLAGS] & F_END_TURN != 0 {
        fx.publish(ParamKey::EndTurn, 1);
        return Flow::Goto(label);
    }
    if e.p[FLAGS] & F_END_PLAYER_ACTION != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    let thrower_is_acting = thrower == pos.acting.slot;
    if thrower_is_acting && pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && !pos.acting.flag(ap::HAS_FED) {
        return Flow::Goto(label);
    }
    if action == PlayerAction::HandOver && thrower_is_acting && catcher != 0 {
        pos.acting.set_flag(ap::HAS_PASSED, true);
        pos.g.concession_possible = false;
        let t = pos.active_turn();
        t.set_flag(td::HAND_OVER_USED, true);
        t.set_flag(td::TURN_STARTED, true);
        return Flow::Next;
    }
    let from = pos.board.coord(thrower);
    let in_range = from.is_some() && pos.g.pass_coordinate.is_some() && pass_distance(pos, from, pos.g.pass_coordinate).is_some();
    if in_range && thrower_is_acting && action == PlayerAction::Pass {
        pos.acting.set_flag(ap::HAS_PASSED, true);
        pos.g.concession_possible = false;
        let t = pos.active_turn();
        t.set_flag(td::TURN_STARTED, true);
        t.set_flag(td::PASS_USED, true);
        return Flow::Next;
    }
    // Nothing fits (the throw is out of range): the turn ends, the ball stays.
    fx.publish(ParamKey::EndTurn, 1);
    Flow::Goto(label)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::CatcherId => {
            e.p[CATCHER] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                return Recv::Unknown;
            }
        }
        ParamKey::EndTurn => e.p[FLAGS] = e.p[FLAGS] & !F_END_TURN | if p.v != 0 { F_END_TURN } else { 0 },
        ParamKey::EndPlayerAction => {
            e.p[FLAGS] = e.p[FLAGS] & !F_END_PLAYER_ACTION | if p.v != 0 { F_END_PLAYER_ACTION } else { 0 }
        }
        ParamKey::TargetCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if !c.is_on_pitch() {
                return Recv::Unknown;
            }
            e.p[TARGET] = c.pack() + 1;
        }
        _ => {}
    }
    Recv::Pass
}

/// The slot of a payload word that holds slot + 1.
pub fn slot_of(word: i16) -> Slot {
    if word == 0 {
        NO_SLOT
    } else {
        (word - 1) as Slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{StepId, Weather};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::state::Position;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;

    fn game(action: PlayerAction) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.concession_possible = true;
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        pos.acting.action = Some(action);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(target: Coord) -> Entry {
        let mut e = Entry::new(StepId::InitPassing).with(GOTO_ON_END, Label::END_PASSING as i16);
        if target.is_some() {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::TargetCoordinate, v: target.pack() as i32 }), Recv::Pass);
        }
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    /// `no_thrower_waits_for_command`: the wait is not played.
    #[test]
    fn without_a_thrower_the_step_is_unported() {
        let mut c = game(PlayerAction::Pass);
        assert_eq!(run(&mut c, &mut step(Coord::NONE)).0, Flow::Unported);
    }

    /// `end_turn_set_goes_to_label`, `a_deselect_ends_the_player_action`.
    #[test]
    fn the_end_of_the_turn_or_the_action_goes_to_the_label() {
        for (flag, key) in [(F_END_TURN, ParamKey::EndTurn), (F_END_PLAYER_ACTION, ParamKey::EndPlayerAction)] {
            let mut c = game(PlayerAction::Pass);
            let mut e = step(Coord::new(11, 7)).with(FLAGS, flag);
            let (flow, out) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Goto(Label::END_PASSING));
            assert_eq!(out, vec![(ParamKey::CatcherId, MATE as i32), (key, 1)]);
            assert!(!c.pos.acting.flag(ap::HAS_PASSED));
        }
    }

    /// `pass_action_sets_has_passed_and_pass_used_and_clears_concession`: the target makes the
    /// acting player the thrower and the player on the square the catcher.
    #[test]
    fn a_pass_in_range_goes_on() {
        let mut c = game(PlayerAction::Pass);
        let mut e = step(Coord::new(11, 7));
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out, vec![(ParamKey::CatcherId, MATE as i32)]);
        assert_eq!((c.pos.g.thrower, c.pos.g.thrower_action), (THROWER, Some(PlayerAction::Pass)));
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(11, 7));
        assert!(c.pos.acting.flag(ap::HAS_PASSED) && !c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, td::TURN_STARTED | td::PASS_USED);
        assert_eq!((e.p[CATCHER], e.p[TARGET]), (MATE as i16 + 1, 0));
        // An empty square: no catcher.
        let mut c = game(PlayerAction::Pass);
        let (flow, out) = run(&mut c, &mut step(Coord::new(12, 9)));
        assert_eq!((flow, out), (Flow::Next, vec![]));
    }

    /// `hand_over_action_sets_hand_over_used`.
    #[test]
    fn a_hand_over_with_a_catcher_goes_on() {
        let mut c = game(PlayerAction::HandOver);
        let (flow, out) = run(&mut c, &mut step(Coord::new(11, 7)));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out, vec![(ParamKey::CatcherId, MATE as i32)]);
        assert!(c.pos.acting.flag(ap::HAS_PASSED) && !c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, td::TURN_STARTED | td::HAND_OVER_USED);
    }

    /// `a_give_with_a_stale_coordinate_on_the_thrower_ends_the_turn`,
    /// `a_give_derived_from_the_coordinate_still_works_for_another_player`.
    #[test]
    fn the_catcher_comes_from_the_pass_coordinate_but_is_never_the_thrower() {
        let mut c = game(PlayerAction::HandOver);
        c.pos.g.thrower = THROWER;
        c.pos.g.thrower_action = Some(PlayerAction::HandOver);
        c.pos.g.pass_coordinate = Coord::new(10, 7);
        let (flow, out) = run(&mut c, &mut step(Coord::NONE));
        assert_eq!((flow, out), (Flow::Goto(Label::END_PASSING), vec![(ParamKey::EndTurn, 1)]));
        assert!(!c.pos.acting.flag(ap::HAS_PASSED));

        c.pos.g.pass_coordinate = Coord::new(11, 7);
        let (flow, out) = run(&mut c, &mut step(Coord::NONE));
        assert_eq!((flow, out), (Flow::Next, vec![(ParamKey::CatcherId, MATE as i32)]));
        assert!(c.pos.turn[0].flag(td::HAND_OVER_USED));
    }

    /// `blood_lust_thrower_is_acting_and_not_fed_goes_to_label`,
    /// `blood_lust_thrower_is_acting_and_fed_continues`.
    #[test]
    fn blood_lust_without_a_bite_goes_to_the_label() {
        let mut c = game(PlayerAction::Pass);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let (flow, out) = run(&mut c, &mut step(Coord::new(11, 7)));
        assert_eq!((flow, out), (Flow::Goto(Label::END_PASSING), vec![(ParamKey::CatcherId, MATE as i32)]));
        let mut c = game(PlayerAction::Pass);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST | ap::HAS_FED, true);
        assert_eq!(run(&mut c, &mut step(Coord::new(11, 7))).0, Flow::Next);
    }

    /// `out_of_range_pass_ends_the_turn_without_advancing`,
    /// `long_pass_in_a_blizzard_is_out_of_range_and_ends_the_turn`,
    /// `short_pass_in_a_blizzard_is_still_in_range`.
    #[test]
    fn a_pass_out_of_range_ends_the_turn() {
        let mut c = game(PlayerAction::Pass);
        let (flow, out) = run(&mut c, &mut step(Coord::new(25, 0)));
        assert_eq!((flow, out), (Flow::Goto(Label::END_PASSING), vec![(ParamKey::EndTurn, 1)]));
        assert!(!c.pos.acting.flag(ap::HAS_PASSED) && c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, 0);

        let mut c = game(PlayerAction::Pass);
        c.pos.g.weather = Weather::Blizzard;
        assert_eq!(run(&mut c, &mut step(Coord::new(18, 7))).0, Flow::Goto(Label::END_PASSING));
        let mut c = game(PlayerAction::Pass);
        c.pos.g.weather = Weather::Blizzard;
        assert_eq!(run(&mut c, &mut step(Coord::new(14, 7))).0, Flow::Next);
        let mut c = game(PlayerAction::Pass);
        assert_eq!(run(&mut c, &mut step(Coord::new(18, 7))).0, Flow::Next);
    }

    /// The throws of the other kinds, and a target while the defender dumps off.
    #[test]
    fn the_other_throws_are_unported() {
        for a in [PlayerAction::ThrowBomb, PlayerAction::HailMaryPass, PlayerAction::HailMaryBomb, PlayerAction::DumpOff] {
            let mut c = game(a);
            assert_eq!(run(&mut c, &mut step(Coord::new(11, 7))).0, Flow::Unported, "{a:?}");
        }
        let mut c = game(PlayerAction::Pass);
        c.pos.g.defender = MATE;
        c.pos.g.defender_action = Some(PlayerAction::DumpOff);
        assert_eq!(run(&mut c, &mut step(Coord::new(11, 7))).0, Flow::Unported);
    }

    #[test]
    fn the_parameters_are_stored_and_pass() {
        let mut e = Entry::new(StepId::InitPassing);
        for (key, v) in [
            (ParamKey::GotoLabelOnEnd, Label::END_PASSING as i32),
            (ParamKey::CatcherId, 4),
            (ParamKey::EndTurn, 1),
            (ParamKey::EndPlayerAction, 1),
            (ParamKey::TargetCoordinate, Coord::new(3, 4).pack() as i32),
            (ParamKey::NrOfDice, 2),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p, [Label::END_PASSING as i16, 5, 3, Coord::new(3, 4).pack() + 1, 0, 0]);
        set_param(&mut e, &Param { key: ParamKey::CatcherId, v: NO_PLAYER as i32 });
        assert_eq!(e.p[CATCHER], 0);
        assert_eq!(slot_of(5), 4);
        assert_eq!(slot_of(0), NO_SLOT);
    }
}
