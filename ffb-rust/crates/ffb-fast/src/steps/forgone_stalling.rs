//! bb2025 `StepForgoneStalling`: `ffb-engine/src/step/bb2025/shared/step_forgone_stalling.rs`.
//!
//! Ported: the three gates (turn mode REGULAR, CHECK_FORGO, the stalling option), the search for
//! the playing team's active ball carrier, and `is_considered_stalling`
//! (`select::is_considered_stalling`), and the staller (`stalling_player::handle_staller`).
//! Unported: what that function does not decide (a Squig Rage carrier, a route over a trap
//! door square), and a rock injury `handle_staller` does not hold.
//!
//! Payload: CHECK_FORGO.

use crate::board::{Slot, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::select::{has_ball, is_considered_stalling};
use crate::stack::Entry;
use crate::state::opt;
use crate::steps::stalling_player::handle_staller;
use crate::steps::Field;

pub const CHECK_FORGO: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("checkForgo", CHECK_FORGO)];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    if pos.g.turn_mode != TurnMode::Regular || e.p[CHECK_FORGO] == 0 || pos.g.options & opt::ENABLE_STALLING_CHECK == 0 {
        return Flow::Next;
    }
    // The first player of the playing team, in team order, that has the ball and is active.
    let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
    let mut i = 0;
    while i < TEAM_SLOTS {
        let slot = (base + i) as Slot;
        i += 1;
        if has_ball(pos, slot) && pos.board.state(slot).is_some_and(|ps| ps.is_active()) {
            return match is_considered_stalling(pos, slot) {
                Ok(false) => Flow::Next,
                // `handle_staller`: the roll against the turn number, the rock's
                // drop-player context (head: DROP_PLAYER_CONTEXT, no Steady Footing).
                Ok(true) => {
                    // `ReportPlayerEvent(player, "is stalling")`, before `handleStaller`.
                    if D::RECORDS {
                        use crate::report::{player_event, Rep};
                        ctx.dice.report(Rep::PlayerEvent { slot, code: player_event::IS_STALLING, skill: 0 });
                    }
                    handle_staller(ctx, slot, fx)
                }
                // (a) The refusals are Squig Rage (refused at entry) and the kick-off return
                // (the turn mode is Regular here).
                Err(_) => {
                    debug_assert!(false, "is_considered_stalling refused");
                    Flow::Unported
                }
            };
        }
    }
    Flow::Next
}

/// `set_parameter`: CHECK_FORGO, not consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::CheckForgo {
        e.p[CHECK_FORGO] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.options |= opt::ENABLE_STALLING_CHECK;
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, check_forgo: bool) -> Flow {
        let mut e = Entry::new(StepId::ForgoneStalling).with(CHECK_FORGO, check_forgo as i16);
        let calls = c.dice.calls;
        let flow = start(c, &mut e, &mut Fx::new());
        assert_eq!(c.dice.calls, calls);
        flow
    }

    fn carrier(c: &mut Ctx<SeededDice>, slot: Slot, state: u32) {
        c.pos.board.set_coord(slot, Coord::new(10, 7));
        c.pos.board.set_state(slot, PState(state));
        c.pos.g.ball = Coord::new(10, 7);
        c.pos.g.ball_in_play = true;
    }

    /// step_forgone_stalling.rs `not_regular_turn_mode_skips`, `check_forgo_false_skips`,
    /// `option_disabled_skips`, `no_ball_carrier_skips_without_panic`.
    #[test]
    fn the_gates_skip_the_step() {
        let mut c = ctx();
        carrier(&mut c, 3, STANDING | BIT_ACTIVE);
        c.pos.g.turn_mode = TurnMode::Blitz;
        assert_eq!(run(&mut c, true), Flow::Next);
        c.pos.g.turn_mode = TurnMode::Regular;
        assert_eq!(run(&mut c, false), Flow::Next);
        c.pos.g.options = 0;
        assert_eq!(run(&mut c, true), Flow::Next);
        let mut c = ctx();
        assert_eq!(run(&mut c, true), Flow::Next);
    }

    /// Java `filter(hasBall && isActive)`: a carrier that is not active, or of the other team,
    /// is not looked at; a marked carrier is not stalling (guard 3).
    #[test]
    fn only_an_active_unmarked_carrier_of_the_playing_team_is_checked() {
        let mut c = ctx();
        carrier(&mut c, 3, STANDING);
        assert_eq!(run(&mut c, true), Flow::Next);
        let mut c = ctx();
        carrier(&mut c, 40, STANDING | BIT_ACTIVE);
        assert_eq!(run(&mut c, true), Flow::Next);
        let mut c = ctx();
        carrier(&mut c, 3, STANDING | BIT_ACTIVE);
        c.pos.board.set_coord(40, Coord::new(11, 7));
        c.pos.board.set_state(40, PState(STANDING));
        assert_eq!(run(&mut c, true), Flow::Next);
        // Unmarked: the route search decides (guard 4). Out of reach of the end zone he is not
        // stalling; within reach he is, and the staller is handled (`handle_staller`): after
        // turn 6 without a die.
        let mut c = ctx();
        carrier(&mut c, 3, STANDING | BIT_ACTIVE);
        c.pos.players[3].stats[crate::state::stat::MA] = 6;
        assert_eq!(run(&mut c, true), Flow::Next);
        c.pos.board.set_coord(3, Coord::new(20, 7));
        c.pos.g.ball = Coord::new(20, 7);
        c.pos.turn[0].turn_nr = 7;
        c.pos.g.home_playing = true;
        assert_eq!(run(&mut c, true), Flow::Next);
    }

    /// step_forgone_stalling.rs, the staller (`handle_staller`): up to turn 6 the d6; a hit
    /// publishes the rock's drop-player context.
    #[test]
    fn a_staller_is_handled() {
        let mut c = ctx();
        carrier(&mut c, 3, STANDING | BIT_ACTIVE);
        c.pos.players[3].stats[crate::state::stat::MA] = 6;
        c.pos.players[3].stats[crate::state::stat::AV] = 9;
        c.pos.board.set_coord(3, Coord::new(20, 7));
        c.pos.g.ball = Coord::new(20, 7);
        c.pos.g.home_playing = true;
        c.pos.turn[0].turn_nr = 1;
        let mut e = Entry::new(StepId::ForgoneStalling).with(CHECK_FORGO, 1);
        let mut fx = Fx::new();
        let calls = c.dice.calls;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        // The d6, the d26, the armour (and maybe the injury and casualty dice).
        assert!(c.dice.calls >= calls + 4);
        let p = fx.published(0).expect("the context");
        // Head StallingExtension.java:141 (engine 0764211c5): DROP_PLAYER_CONTEXT.
        assert_eq!(p.key, ParamKey::DropPlayerContext);
        assert!(crate::injury::DropCtx::unpack(p.v).is_some());
    }

    /// step_forgone_stalling.rs `set_parameter_check_forgo_accepted`, `set_parameter_other_rejected`.
    #[test]
    fn check_forgo_is_stored_and_not_consumed() {
        let mut e = Entry::new(StepId::ForgoneStalling);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CheckForgo, v: 1 }), Recv::Pass);
        assert_eq!(e.p[CHECK_FORGO], 1);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
