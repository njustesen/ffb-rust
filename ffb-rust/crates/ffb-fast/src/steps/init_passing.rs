//! bb2025 `StepInitPassing`: `ffb-engine/src/step/mixed/pass/step_init_passing.rs`, the first
//! step of the Pass sequence.
//!
//! Ported: `execute_step` for a thrower that passes or hands the ball over: the target square
//! the sequence was built with (the pass coordinate, the catcher on it, the acting player as
//! the thrower), the catcher taken from the pass coordinate when none was handed in, the end
//! of the turn or of the action, the Blood Lust exit, the hand-over, the pass in range, and
//! the turn that ends when nothing fits (a pass out of range). With no thrower or no thrower
//! action the step waits for the throw (`command`). The dump-off: the defender (on a command,
//! the target selection's player, else the defender) throws with the defender action; in
//! range the step goes on, and in DUMP_OFF it waits for the defending coach's target.
//!
//! The Hail Mary pass goes on wherever it is thrown (HAS_PASSED, PASS_USED).
//!
//! Unported: the commands `command` names.
//!
//! Payload: the label to go to at the end, the catcher (slot + 1), the two flags, and the
//! target square of the sequence (`Coord::pack` + 1; the engine step does not save it, and the
//! step takes it when it runs).

use crate::board::{NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::passing::pass_distance;
use crate::rules::{act, Action, Ctx};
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
    // state. This step is the first of that sequence and starts right after the push.
    pos.g.pass_skill_used = false;
    pos.g.pass_result = crate::state::pass_result::NONE;
    pos.g.interceptor = crate::board::NO_SLOT;
    pos.g.interceptor_chosen = false;
    pos.g.using_blast_it = false;
    pos.g.pass_old_turn_mode = None;
    execute_step(ctx, e, fx)
}

/// `handle_command` (PASS_RANGE_GUARD on): CLIENT_PASS makes the acting player the thrower
/// with his action, the target the pass coordinate and the player on it the catcher, when the
/// target is in range (a Hail Mary needs only a target); out of range the command changes
/// nothing and the step waits again. CLIENT_END_TURN and the deselect set their flags. Then
/// `execute_step`.
///
/// Unported: every other command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::PASS => {
            let pos = &mut ctx.pos;
            let target = Coord::unpack(a.a);
            if !target.is_on_pitch() {
                return Flow::Unported;
            }
            // The target selection's player (else the defender) throws when he dumps off.
            let defender = match pos.target {
                Some(t) => t.selected,
                None => pos.g.defender,
            };
            let (thrower, action) = if defender != NO_SLOT && pos.g.defender_action == Some(PlayerAction::DumpOff) {
                (defender, pos.g.defender_action)
            } else {
                (pos.acting.slot, pos.acting.action)
            };
            let in_range = if matches!(action, Some(PlayerAction::HailMaryPass) | Some(PlayerAction::HailMaryBomb)) {
                true
            } else {
                let from = if thrower == NO_SLOT { Coord::NONE } else { pos.board.coord(thrower) };
                from.is_some() && pass_distance(pos, from, target).is_some()
            };
            if in_range {
                pos.g.pass_coordinate = target;
                let catcher = pos.board.player_at(target);
                e.p[CATCHER] = if catcher == NO_SLOT { 0 } else { catcher as i16 + 1 };
                pos.g.thrower = thrower;
                pos.g.thrower_action = action;
            }
        }
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        act::END_PLAYER_ACTION => e.p[FLAGS] |= F_END_PLAYER_ACTION,
        _ => return Flow::Unported,
    }
    execute_step(ctx, e, fx)
}

/// `execute_step`.
fn execute_step<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[TARGET] != 0 {
        let target = Coord::unpack(e.p[TARGET] - 1);
        e.p[TARGET] = 0;
        pos.g.pass_coordinate = target;
        let catcher = pos.board.player_at(target);
        e.p[CATCHER] = if catcher == NO_SLOT { 0 } else { catcher as i16 + 1 };
        // The dump-off makes the defender the thrower.
        if pos.g.defender != NO_SLOT && pos.g.defender_action == Some(PlayerAction::DumpOff) {
            pos.g.thrower = pos.g.defender;
            pos.g.thrower_action = pos.g.defender_action;
        } else {
            pos.g.thrower = pos.acting.slot;
            pos.g.thrower_action = pos.acting.action;
        }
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
    // The engine step waits for a command (the bomb re-throw, the second All You Can Eat bomb,
    // an ignored throw out of range: the target prompt).
    let Some(action) = pos.g.thrower_action else {
        return Flow::Continue;
    };
    if thrower == NO_SLOT {
        return Flow::Continue;
    }
    // (m37 round 6) A thrower action of another kind takes no branch below: the engine's tail,
    // the end of the turn (after the end flags and Blood Lust, as for a throw out of range).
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
    // A bomb of the acting player in range, a Hail Mary bomb: no PASS_USED.
    if (in_range && thrower_is_acting && action == PlayerAction::ThrowBomb) || action == PlayerAction::HailMaryBomb {
        if thrower_is_acting {
            pos.acting.set_flag(ap::HAS_PASSED, true);
        }
        pos.active_turn().set_flag(td::TURN_STARTED, true);
        pos.g.concession_possible = false;
        return Flow::Next;
    }
    // A PASS of the acting player in range, a Hail Mary pass anywhere.
    if (in_range && thrower_is_acting && action == PlayerAction::Pass) || action == PlayerAction::HailMaryPass {
        pos.acting.set_flag(ap::HAS_PASSED, true);
        pos.g.concession_possible = false;
        let t = pos.active_turn();
        t.set_flag(td::TURN_STARTED, true);
        t.set_flag(td::PASS_USED, true);
        return Flow::Next;
    }
    // A bomb or a dump-off in range, the thrower not the acting player as a rule.
    if in_range && matches!(action, PlayerAction::ThrowBomb | PlayerAction::DumpOff) {
        if thrower_is_acting {
            pos.acting.set_flag(ap::HAS_PASSED, true);
        }
        return Flow::Next;
    }
    // The dump-off waits for the defending coach's target (`DumpOffTarget`).
    if pos.g.turn_mode == crate::enums::TurnMode::DumpOff && action == PlayerAction::DumpOff {
        return Flow::Continue;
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
                // (a) The fast core publishes a slot or none.
                debug_assert!(false, "a CATCHER_ID that is no slot");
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
                // (a) The Pass sequence is built with a target on the pitch or none.
                debug_assert!(false, "a TARGET_COORDINATE off the pitch");
                return Recv::Unknown;
            }
            e.p[TARGET] = c.pack() + 1;
        }
        _ => {}
    }
    Recv::Pass
}

/// The slot of a payload word that holds slot + 1 (the tests' reader).
#[cfg(test)]
pub fn slot_of(word: i16) -> crate::board::Slot {
    if word == 0 {
        NO_SLOT
    } else {
        (word - 1) as crate::board::Slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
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

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, a: Action) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &a, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    /// `no_thrower_waits_for_command`, and the bomb re-throw: CLIENT_PASS in range makes the
    /// acting player the thrower and goes on; out of range (PASS_RANGE_GUARD) nothing changes
    /// and the step waits again; END_TURN while no thrower is set keeps it waiting.
    #[test]
    fn without_a_thrower_the_step_waits_for_the_throw() {
        let mut c = game(PlayerAction::ThrowBomb);
        let mut e = step(Coord::NONE);
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!(answer(&mut c, &mut e, Action::new(act::PASS, Coord::new(25, 0).pack(), 0)), (Flow::Continue, vec![]));
        assert_eq!((c.pos.g.thrower, c.pos.g.pass_coordinate), (NO_SLOT, Coord::NONE));
        let (flow, out) = answer(&mut c, &mut e, Action::new(act::PASS, Coord::new(11, 7).pack(), 0));
        assert_eq!((flow, out), (Flow::Next, vec![(ParamKey::CatcherId, MATE as i32)]));
        assert_eq!((c.pos.g.thrower, c.pos.g.thrower_action), (THROWER, Some(PlayerAction::ThrowBomb)));
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(11, 7));
        assert!(c.pos.acting.flag(ap::HAS_PASSED));
        // The Hail Mary bomb needs no range.
        let mut c = game(PlayerAction::HailMaryBomb);
        let mut e = step(Coord::NONE);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::PASS, Coord::new(25, 0).pack(), 0)).0, Flow::Next);
        // END_TURN with no thrower: still waiting; with one: the label.
        let mut c = game(PlayerAction::ThrowBomb);
        let mut e = step(Coord::NONE);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::END_TURN, 0, 0)).0, Flow::Continue);
        c.pos.g.thrower = THROWER;
        c.pos.g.thrower_action = Some(PlayerAction::ThrowBomb);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::END_PLAYER_ACTION, 0, 0)), (Flow::Goto(Label::END_PASSING), vec![(ParamKey::EndTurn, 1)]));
        // Other commands are not played.
        assert_eq!(answer(&mut game(PlayerAction::Pass), &mut step(Coord::NONE), Action::new(act::MOVE, 0, 0)).0, Flow::Unported);
    }

    /// The engine's CLIENT_PASS while the defender dumps off (`handle_command`: the target
    /// selection's player, else the defender, throws with the defender action) and
    /// `blood_lust_check_ignored_when_thrower_is_not_acting_player`: the dump-off in range goes
    /// on without touching the acting player; in DUMP_OFF the step waits for the target first.
    #[test]
    fn the_defender_dumps_off() {
        let dumping = || {
            let mut c = game(PlayerAction::Block);
            c.pos.g.defender = MATE;
            c.pos.g.defender_action = Some(PlayerAction::DumpOff);
            c.pos.g.thrower = MATE;
            c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
            c.pos.g.turn_mode = crate::enums::TurnMode::DumpOff;
            c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
            c
        };
        let mut c = dumping();
        let mut e = step(Coord::NONE);
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        // Out of range from the defender: ignored, still waiting.
        assert_eq!(answer(&mut c, &mut e, Action::new(act::PASS, Coord::new(25, 0).pack(), 0)), (Flow::Continue, vec![]));
        assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
        let (flow, out) = answer(&mut c, &mut e, Action::new(act::PASS, Coord::new(10, 7).pack(), 0));
        assert_eq!((flow, out), (Flow::Next, vec![(ParamKey::CatcherId, THROWER as i32)]));
        assert_eq!((c.pos.g.thrower, c.pos.g.thrower_action), (MATE, Some(PlayerAction::DumpOff)));
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(10, 7));
        assert!(!c.pos.acting.flag(ap::HAS_PASSED) && c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, 0);
        // The target selection's player throws.
        let mut c = dumping();
        c.pos.target = Some(crate::state::TargetSel { selected: 3, ..crate::state::TargetSel::NEW });
        c.pos.board.set_coord(3, Coord::new(12, 7));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        assert_eq!(answer(&mut c, &mut step(Coord::NONE), Action::new(act::PASS, Coord::new(13, 7).pack(), 0)).0, Flow::Next);
        assert_eq!(c.pos.g.thrower, 3);
        // The target the sequence was built with.
        let mut c = dumping();
        assert_eq!(run(&mut c, &mut step(Coord::new(12, 9))), (Flow::Next, vec![]));
        assert_eq!((c.pos.g.thrower, c.pos.g.pass_coordinate), (MATE, Coord::new(12, 9)));
    }

    /// step_init_passing.rs `execute_step` with a thrower action no branch takes (m37 round
    /// 6): the catcher published, the tail ends the turn; nothing marked.
    #[test]
    fn a_thrower_action_of_no_throw_ends_the_turn() {
        let mut c = game(PlayerAction::Move);
        let mut e = step(Coord::new(11, 7));
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Goto(Label::END_PASSING));
        assert_eq!(out, vec![(ParamKey::CatcherId, MATE as i32), (ParamKey::EndTurn, 1)]);
        assert_eq!(c.pos.g.thrower_action, Some(PlayerAction::Move));
        assert!(!c.pos.acting.flag(ap::HAS_PASSED));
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

    /// The engine's THROW_BOMB / HAIL_MARY_BOMB branches: a bomb in range of the acting player
    /// has passed and starts the turn without PASS_USED; a bomb out of range ends the turn; a
    /// Hail Mary bomb needs no range.
    #[test]
    fn a_bomb_in_range_goes_on_without_pass_used() {
        let mut c = game(PlayerAction::ThrowBomb);
        let (flow, out) = run(&mut c, &mut step(Coord::new(12, 9)));
        assert_eq!((flow, out), (Flow::Next, vec![]));
        assert!(c.pos.acting.flag(ap::HAS_PASSED) && !c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, td::TURN_STARTED);
        let mut c = game(PlayerAction::ThrowBomb);
        assert_eq!(run(&mut c, &mut step(Coord::new(25, 0))), (Flow::Goto(Label::END_PASSING), vec![(ParamKey::EndTurn, 1)]));
        let mut c = game(PlayerAction::HailMaryBomb);
        assert_eq!(run(&mut c, &mut step(Coord::new(25, 0))).0, Flow::Next);
        assert_eq!(c.pos.turn[0].flags, td::TURN_STARTED);
    }

    /// The engine's PASS / HAIL_MARY_PASS branch: a Hail Mary pass goes on wherever it is thrown,
    /// with HAS_PASSED and PASS_USED; `handle_command_pass` (step_init_passing.rs): "a Hail Mary
    /// is in range anywhere".
    #[test]
    fn a_hail_mary_pass_goes_on_out_of_range() {
        let mut c = game(PlayerAction::HailMaryPass);
        let (flow, out) = run(&mut c, &mut step(Coord::new(25, 0)));
        assert_eq!((flow, out), (Flow::Next, vec![]));
        assert_eq!((c.pos.g.thrower, c.pos.g.thrower_action), (THROWER, Some(PlayerAction::HailMaryPass)));
        assert!(c.pos.acting.flag(ap::HAS_PASSED) && !c.pos.g.concession_possible);
        assert_eq!(c.pos.turn[0].flags, td::TURN_STARTED | td::PASS_USED);
        let mut c = game(PlayerAction::HailMaryPass);
        assert_eq!(run(&mut c, &mut step(Coord::new(11, 7))), (Flow::Next, vec![(ParamKey::CatcherId, MATE as i32)]));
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
