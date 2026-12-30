//! bb2025 `StepInitThrowTeamMate`: `ffb-engine/src/step/bb2025/ttm/step_init_throw_team_mate.rs`,
//! the first step of the ThrowTeamMate sequence.
//!
//! Ported: `execute_step` whole (the end of the turn or of the action; with the thrown player
//! and no target, the thrown player is picked up and the step waits for the target; with a
//! target, the pass coordinate and the range test), and the commands `Action::ThrowTeamMate`
//! (the thrown player first, then the target square), `Action::EndTurn` and
//! `Action::EndPlayerAction`.
//!
//! Unported: every other command (`KickTeamMate`, `ThrowTeamMateCommand`, `ChangePlayerAction`,
//! `Acknowledge`, and the commands the engine step ignores and then runs `execute_step` for);
//! picking a player up with no acting player.
//!
//! Payload: the label to go to at the end, the thrown player (slot + 1, 0 = none), the target
//! square (held when `PH_TARGET` of `Entry::phase` is set), and the flags.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::passing::ttm_distance;
use crate::pstate::{PState, PICKED_UP, STANDING};
use crate::rules::{act, Action, Ctx};
use crate::select::change_player_action;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 1;
/// `target_coordinate`, packed; it has a value when `PH_TARGET` is set.
pub const TARGET: usize = 2;
pub const FLAGS: usize = 3;

pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const F_KICKED: i16 = 1 << 2;
/// `Entry::phase`: the step holds a target square.
pub const PH_TARGET: u8 = 1 << 0;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::new("targetCoordinate", TARGET, FieldKind::Coord, 0).written(PH_TARGET),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::bit("isKickedPlayer", FLAGS, 2),
];
pub const UNSET: &[&str] = &[];

fn set_target(e: &mut Entry, c: Coord) {
    e.p[TARGET] = c.pack();
    e.phase |= PH_TARGET;
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        act::END_PLAYER_ACTION => e.p[FLAGS] |= F_END_PLAYER_ACTION,
        act::THROW_TEAM_MATE => {
            if e.p[THROWN] != 0 {
                // The square comes from the acting player's side of the pitch.
                let slot = ctx.pos.acting.slot;
                let home = if slot != NO_SLOT { is_home_slot(slot) } else { ctx.pos.g.home_playing };
                let c = Coord::unpack(a.b);
                set_target(e, if home { c } else { c.transform() });
            } else {
                if a.a < 0 || a.a >= SLOTS as i16 {
                    return Flow::Unported;
                }
                e.p[THROWN] = a.a + 1;
            }
        }
        _ => return Flow::Unported,
    }
    execute(ctx, e, fx)
}

/// `execute_step`.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    if e.p[FLAGS] & F_END_TURN != 0 {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CheckForgo, 1);
        return Flow::Goto(label);
    }
    if e.p[FLAGS] & F_END_PLAYER_ACTION != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    // No player chosen yet: the step waits for the command that names one.
    if e.p[THROWN] == 0 {
        return Flow::Continue;
    }
    let thrown = (e.p[THROWN] - 1) as Slot;
    let pos = &mut ctx.pos;
    let thrower = pos.acting.slot;
    if e.phase & PH_TARGET != 0 {
        let target = Coord::unpack(e.p[TARGET]);
        pos.g.pass_coordinate = target;
        // The range ruler exists when the square is in range; else the step waits for another.
        let from = if thrower == NO_SLOT { Coord::NONE } else { pos.board.coord(thrower) };
        return if ttm_distance(from, target).is_some() { Flow::Next } else { Flow::Continue };
    }
    // (a): the sequence is built for the acting player (InitSelecting's ThrowTeamMate /
    // KickTeamMate activation), so the thrower is set. (The engine would change the action of a
    // player with an empty id: nothing for an absent player.)
    debug_assert!(thrower != NO_SLOT, "a team-mate throw without a thrower");
    pos.g.defender = thrown;
    let old = pos.board.state(thrown).unwrap_or(PState(STANDING));
    let state = old.change_base(PICKED_UP);
    pos.board.set_state(thrown, state);
    let coord = pos.board.coord(thrown);
    let has_ball = coord.is_some() && pos.g.ball == coord && !pos.g.ball_moving;
    let action = if e.p[FLAGS] & F_KICKED != 0 { PlayerAction::KickTeamMate } else { PlayerAction::ThrowTeamMate };
    if thrower != NO_SLOT {
        // (m37, class a) Total: `acting::change_acting_player` no longer refuses (the Wisdom
        // grant's removal is held) and `moves::update_move_squares` never does.
        let changed = change_player_action(pos, &mut ctx.dice, thrower, action, false);
        debug_assert!(changed.is_ok(), "change_player_action refused");
    }
    fx.publish(ParamKey::ThrownPlayerId, thrown as i32);
    fx.publish(ParamKey::ThrownPlayerState, state.0 as i32);
    fx.publish(ParamKey::OldDefenderState, old.0 as i32);
    fx.publish(ParamKey::ThrownPlayerCoordinate, coord.pack() as i32);
    fx.publish(ParamKey::ThrownPlayerHasBall, has_ball as i32);
    Flow::Continue
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::TargetCoordinate => set_target(e, Coord::unpack(p.v as i16)),
        ParamKey::ThrownPlayerId => e.p[THROWN] = crate::steps::throw_team_mate::player_word(p.v),
        ParamKey::IsKickedPlayer => e.p[FLAGS] = e.p[FLAGS] & !F_KICKED | if p.v != 0 { F_KICKED } else { 0 },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{BIT_ACTIVE, MOVING};
    use crate::state::Position;
    use crate::steps::NO_PLAYER;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        pos.acting.action = Some(PlayerAction::ThrowTeamMate);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::InitThrowTeamMate).with(GOTO_ON_END, Label::END_THROW_TEAM_MATE as i16)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `start_no_player_waits`.
    #[test]
    fn without_a_thrown_player_the_step_waits() {
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert_eq!((c.pos.g.defender, c.pos.board.state(MATE)), (NO_SLOT, Some(PState(STANDING | BIT_ACTIVE))));
    }

    /// `end_turn_command_goes_to_label`, `end_turn_command_publishes_check_forgo`, and the end
    /// of the action.
    #[test]
    fn the_end_of_the_turn_or_the_action_goes_to_the_label() {
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!(published(&fx), vec![(ParamKey::EndTurn, 1), (ParamKey::CheckForgo, 1)]);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(
            command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx),
            Flow::Goto(Label::END_THROW_TEAM_MATE)
        );
        assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
    }

    /// The thrown player the sequence names is picked up: he is the defender, his state is
    /// PICKED_UP, and the five parameters go out; the step waits for the square.
    #[test]
    fn the_thrown_player_is_picked_up() {
        let mut c = game();
        c.pos.g.ball = Coord::new(11, 7);
        let mut e = step();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: MATE as i32 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let old = PState(STANDING | BIT_ACTIVE);
        let up = PState(PICKED_UP | BIT_ACTIVE);
        assert_eq!(c.pos.g.defender, MATE);
        assert_eq!(c.pos.board.state(MATE), Some(up));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::ThrownPlayerId, MATE as i32),
                (ParamKey::ThrownPlayerState, up.0 as i32),
                (ParamKey::OldDefenderState, old.0 as i32),
                (ParamKey::ThrownPlayerCoordinate, Coord::new(11, 7).pack() as i32),
                (ParamKey::ThrownPlayerHasBall, 1),
            ]
        );
        assert_eq!(c.dice.calls, 0);
    }

    /// The square: in range the pass coordinate is set and the sequence goes on; out of range
    /// the step waits for another. The away team's square is mirrored.
    #[test]
    fn the_target_square_is_tested_for_range() {
        let mut c = game();
        let mut e = step().with(THROWN, MATE as i16 + 1);
        let mut fx = Box::new(Fx::new());
        let far = Action::new(act::THROW_TEAM_MATE, MATE as i16, Coord::new(20, 7).pack());
        assert_eq!(command(&mut c, &mut e, &far, &mut fx), Flow::Continue);
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(20, 7));
        let near = Action::new(act::THROW_TEAM_MATE, MATE as i16, Coord::new(14, 9).pack());
        assert_eq!(command(&mut c, &mut e, &near, &mut fx), Flow::Next);
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(14, 9));
        assert!(published(&fx).is_empty());
        assert_eq!(c.pos.board.state(MATE), Some(PState(STANDING | BIT_ACTIVE)));

        let mut c = game();
        c.pos.acting.slot = 40;
        c.pos.board.set_coord(40, Coord::new(12, 7));
        let mut e = step().with(THROWN, 42);
        assert_eq!(command(&mut c, &mut e, &near, &mut fx), Flow::Next);
        assert_eq!(c.pos.g.pass_coordinate, Coord::new(14, 9).transform());
    }

    /// A command that names the player first: the player is taken and picked up.
    #[test]
    fn a_command_names_the_thrown_player() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::THROW_TEAM_MATE, MATE as i16, Coord::new(14, 9).pack());
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
        assert_eq!(e.p[THROWN], MATE as i16 + 1);
        assert_eq!(e.phase & PH_TARGET, 0);
        assert_eq!(c.pos.board.state(MATE).map(|s| s.base()), Some(PICKED_UP));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::MOVE, 0, 0), &mut fx), Flow::Unported);
    }

    #[test]
    fn the_parameters_are_stored_and_pass() {
        let mut e = Entry::new(StepId::InitThrowTeamMate);
        for (key, v) in [
            (ParamKey::GotoLabelOnEnd, Label::END_THROW_TEAM_MATE as i32),
            (ParamKey::ThrownPlayerId, 0),
            (ParamKey::IsKickedPlayer, 1),
            (ParamKey::TargetCoordinate, Coord::new(3, 4).pack() as i32),
            (ParamKey::EndTurn, 1),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p, [Label::END_THROW_TEAM_MATE as i16, 1, Coord::new(3, 4).pack(), F_KICKED, 0, 0]);
        assert_eq!(e.phase, PH_TARGET);
        set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: NO_PLAYER as i32 });
        assert_eq!(e.p[THROWN], 0);
    }
}
