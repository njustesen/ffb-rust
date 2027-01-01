//! bb2025 `StepStallingPlayer`: `ffb-engine/src/step/bb2025/shared/step_stalling_player.rs`.
//!
//! Ported: every condition that decides whether the staller is handled, and the reset of the
//! stalling flag. The step reads the flag `check_for_staller` set at the activation
//! (`select.rs`); it runs no route search of its own.
//!
//! The staller (the flag set, the acting player still holds the ball, no touchdown, not prone or
//! stunned): [`handle_staller`]. Unported: a rock that hits a player whose injury
//! `injury::handle_rock` does not hold (after the d6 and the x coordinate).
//!
//! Not carried: the "did not stall after all" report; the team's `stalled` mark (the game
//! result, which only the winnings read, is not held; (F17.2 W2) a host-carry record,
//! `Res::Stalled`, with the throw's report).
//!
//! Payload: nothing.

use crate::board::{Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::ParamKey;
use crate::injury::{handle_rock, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::opt;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::Field;

/// `StallingExtension.LAST_STALLING_TURN`.
const LAST_STALLING_TURN: i32 = 6;

/// `StallingExtension::handle_staller` for `slot` with the playing team's turn number, and the
/// steady-footing context the calling step publishes (StepStallingPlayer, StepForgoneStalling):
///
/// 1. after turn 6 nothing is rolled (the rock misses); else a **D6**, which hits on the turn
///    number or more;
/// 2. the team's `stalled` mark (not held, see the module comment; `Res::Stalled`);
/// 3. a miss, or a player without a square: nothing more;
/// 4. a hit: the rock's start square, an x coordinate (**D26**) on the nearer touchline (the
///    animation only); the injury (`injury::handle_rock`); DROP_PLAYER_CONTEXT, the
///    drop-player context of the result (`DropPlayerContext(result, false, true, null, player,
///    HIT_PLAYER, false)`, eligible for Safe Pair of Hands). Head StallingExtension.java:138-141
///    (engine 0764211c5, STEADY_FOOTING_OWN_ACTIVATION): published as DROP_PLAYER_CONTEXT, so the
///    rock bypasses Steady Footing (getting hit by the rock is not part of the player's
///    activation); EndPlayerAction / EndTurn have no STEADY_FOOTING step.
///
/// `Flow::Next`, or `Flow::Unported` for an injury that is not held (the dice drawn).
pub fn handle_staller<D: Dice>(ctx: &mut Ctx<D>, slot: Slot, fx: &mut Fx) -> Flow {
    let turn_nr = ctx.pos.turn[!ctx.pos.g.home_playing as usize].turn_nr as i32;
    if turn_nr > LAST_STALLING_TURN {
        // `ReportThrowAtStallingPlayer(player, 0, false)`: nothing rolled.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::ThrowAtStallingPlayer { slot, roll: 0, ok: false });
            // (F17.2 W2) The team's `stalled` mark (host carry).
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Stalled { home: crate::board::is_home_slot(slot) }));
        }
        return Flow::Next;
    }
    let roll = ctx.dice.d6(RollKind::Other);
    // `ReportThrowAtStallingPlayer(player, roll, successful)`, right after the roll.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::ThrowAtStallingPlayer { slot, roll: roll as i8, ok: roll >= turn_nr });
        ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Stalled { home: crate::board::is_home_slot(slot) }));
    }
    if roll < turn_nr || ctx.pos.board.coord(slot) == crate::geom::Coord::NONE {
        return Flow::Next;
    }
    let _x = ctx.dice.die(26, RollKind::Other);
    let Some(injury) = handle_rock(ctx, slot) else {
        debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT || pos.g.options & opt::ENABLE_STALLING_CHECK == 0 {
        pos.g.stalling = false;
        return Flow::Next;
    }
    let got_rid = pos.g.stalling && !has_ball(pos, slot);
    let scored = check_touchdown(pos);
    let no_stalling = !pos.g.stalling || got_rid || scored;
    let was_stalling = pos.g.stalling;
    pos.g.stalling = false;
    let down = pos.board.state(slot).is_some_and(|s| s.is_prone_or_stunned());
    if no_stalling || down {
        // STALLING_REPORT_ONLY_WHEN_STALLING: `ReportPlayerEvent(player, "did not stall after
        // all")` for a staller who got rid of the ball or scored.
        if D::RECORDS && was_stalling && (got_rid || scored) {
            use crate::report::{player_event, Rep};
            ctx.dice.report(Rep::PlayerEvent { slot, code: player_event::DID_NOT_STALL, skill: 0 });
        }
        return Flow::Next;
    }
    handle_staller(ctx, slot, fx)
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter` takes nothing.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{ParamKey, PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE};
    use crate::state::Position;

    const H1: Slot = 1;

    /// A home player acting at (5,5), the stalling check on.
    fn game(base: u32) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.options |= opt::ENABLE_STALLING_CHECK;
        pos.board.set_coord(H1, Coord::new(5, 5));
        pos.board.set_state(H1, PState(base | BIT_ACTIVE));
        pos.acting.slot = H1;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn give_ball(c: &mut Ctx<SeededDice>, at: Coord) {
        c.pos.g.ball_in_play = true;
        c.pos.g.ball = at;
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::StallingPlayer), &mut fx);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// `null_player_resets_stalling_and_returns_next`.
    #[test]
    fn no_acting_player_resets_the_flag() {
        let mut c = game(MOVING);
        c.pos.acting = crate::state::Acting::NONE;
        c.pos.g.stalling = true;
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `option_disabled_resets_stalling_and_returns_next`: also with the ball in hand.
    #[test]
    fn the_option_off_resets_the_flag() {
        let mut c = game(MOVING);
        c.pos.g.options = 0;
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `no_stalling_flag_returns_next_without_penalty`: a ball carrier that was not flagged.
    #[test]
    fn a_player_that_was_not_flagged_goes_on() {
        let mut c = game(MOVING);
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `got_rid_of_ball_resets_without_penalty`.
    #[test]
    fn a_staller_that_got_rid_of_the_ball_goes_on() {
        let mut c = game(MOVING);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(10, 10));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
        // A ball that is moving is not held either.
        let mut c = game(MOVING);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        c.pos.g.ball_moving = true;
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// `scored`: a staller standing in the away end zone with the ball is not handled.
    #[test]
    fn a_staller_that_scored_goes_on() {
        let mut c = game(MOVING);
        c.pos.board.set_coord(H1, Coord::new(25, 5));
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(25, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// `prone_player_skips_penalty_even_when_stalling`.
    #[test]
    fn a_prone_staller_goes_on() {
        let mut c = game(PRONE);
        c.pos.g.stalling = true;
        give_ball(&mut c, Coord::new(5, 5));
        assert_eq!(run(&mut c), Flow::Next);
        assert!(!c.pos.g.stalling);
    }

    /// Dice that give the listed numbers and record the sides asked for.
    struct Fixed(Vec<i32>, Vec<u32>);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            self.1.push(sides);
            self.0.remove(0)
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1.len() as u64
        }
    }

    fn staller(turn_nr: i16, dice: &[i32]) -> Ctx<Fixed> {
        let c = game(MOVING);
        let mut pos = c.pos;
        pos.g.stalling = true;
        pos.g.home_playing = true;
        pos.turn[0].turn_nr = turn_nr;
        pos.players[H1 as usize].stats[crate::state::stat::AV] = 9;
        pos.g.ball_in_play = true;
        pos.g.ball = Coord::new(5, 5);
        Ctx { pos, dice: Fixed(dice.to_vec(), Vec::new()), path: Path::EMPTY }
    }

    fn run_fixed(c: &mut Ctx<Fixed>) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::StallingPlayer), &mut fx);
        (flow, (0..).map_while(|n| fx.published(n)).map(|p| (p.key, p.v)).collect())
    }

    /// `stalling_detected_with_ball_applies_penalty`, stalling_extension.rs
    /// `handle_staller_after_turn_6_no_roll_needed`: after turn 6 the staller is handled with
    /// no die and nothing published; the flag is reset.
    #[test]
    fn a_staller_after_turn_six_rolls_nothing() {
        let mut c = staller(7, &[]);
        assert_eq!(run_fixed(&mut c), (Flow::Next, vec![]));
        assert!(c.dice.1.is_empty());
        assert!(!c.pos.g.stalling);
    }

    /// stalling_extension.rs `handle_staller` (`roll >= turn_nr`): a d6 below the turn number
    /// misses, nothing more is drawn.
    #[test]
    fn a_rock_below_the_turn_number_misses() {
        let mut c = staller(4, &[3]);
        assert_eq!(run_fixed(&mut c), (Flow::Next, vec![]));
        assert_eq!(c.dice.1, vec![6]);
    }

    /// stalling_extension.rs `a_connecting_rock_is_published_as_drop_player_context_from_own_activation_on`,
    /// step_stalling_player.rs `a_connecting_stalling_rock_bypasses_steady_footing_from_the_switch_on`:
    /// a hit draws the x coordinate (d26), the armour (and on a break the injury) of
    /// `InjuryTypeThrowARockStalling`, and publishes the context: no turnover, eligible for Safe
    /// Pair of Hands, not dropped yet, mode HIT_PLAYER, no attacker.
    #[test]
    fn a_connecting_rock_publishes_the_drop_player_context() {
        use crate::injury::kind;
        // Turn 1: any roll hits. Armour 4 + 4 < 9 holds: PRONE.
        let mut c = staller(1, &[1, 13, 4, 4]);
        let (flow, published) = run_fixed(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.dice.1, vec![6, 26, 6, 6]);
        assert_eq!(published.len(), 1);
        // Head StallingExtension.java:141: DROP_PLAYER_CONTEXT, Steady Footing bypassed.
        assert_eq!(published[0].0, ParamKey::DropPlayerContext);
        let Some(d) = DropCtx::unpack(published[0].1) else { panic!("a drop-player context") };
        assert!(!d.end_turn && d.eligible_for_safe_pair_of_hands && !d.already_dropped && !d.requires_armour_break);
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (H1, NO_SLOT, kind::THROW_A_ROCK));
        assert_eq!(d.injury.mode, crate::enums::ApothecaryMode::HitPlayer);
        assert_eq!((d.injury.base, d.injury.armor_broken), (PRONE, false));
        // Broken (5 + 5 >= 9), injury 4 + 4 = 8: KNOCKED_OUT.
        let mut c = staller(2, &[2, 1, 5, 5, 4, 4]);
        let (_, published) = run_fixed(&mut c);
        let Some(d) = DropCtx::unpack(published[0].1) else { panic!("a drop-player context") };
        assert_eq!((d.injury.base, d.injury.armor_broken), (crate::pstate::KNOCKED_OUT, true));
        assert_eq!(c.dice.1, vec![6, 26, 6, 6, 6, 6]);
    }

    /// A Ball & Chain staller (`handle_injury` breaks his armour first: the type places a failed
    /// armour prone): no armour dice, the injury roll (3 + 4, a stun made a knock-out, no
    /// apothecary). Dwarfen Grit on a broken armour (`injury::grit_blocks`) is not held: it hands
    /// back after the armour dice.
    #[test]
    fn a_rock_on_a_ball_and_chain_or_dwarfen_grit_player() {
        let with = |skill, dice: &[i32]| {
            let mut c = staller(1, dice);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[H1 as usize].set_skills(skills);
            c
        };
        let mut c = with(crate::enums::SkillId::BallAndChain, &[1, 13, 3, 4]);
        let (flow, published) = run_fixed(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.dice.1, vec![6, 26, 6, 6]);
        let Some(d) = DropCtx::unpack(published[0].1) else { panic!("a drop-player context") };
        assert_eq!((d.injury.base, d.injury.armor_broken, d.injury.request), (crate::pstate::KNOCKED_OUT, true, false));
        let mut c = with(crate::enums::SkillId::DwarfenGrit, &[1, 13, 5, 5]);
        crate::entry::assert_refused_at_entry(Flow::Unported, || run_fixed(&mut c).0);
        assert_eq!(c.dice.1, vec![6, 26, 6, 6]);
    }

    /// `set_parameter_returns_false`.
    #[test]
    fn no_parameter_is_taken() {
        let mut e = Entry::new(StepId::StallingPlayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 0 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::StallingPlayer));
    }
}
