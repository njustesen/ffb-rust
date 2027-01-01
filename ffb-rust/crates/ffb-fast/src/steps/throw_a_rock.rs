//! bb2025 `StepThrowARock`: `ffb-engine/src/step/bb2025/inducements/step_throw_a_rock.rs`, and
//! the generator of its sequence, `ffb-engine/src/step/generator/bb2025/throw_a_rock.rs`
//! ([`throw_a_rock`]), with STEADY_FOOTING_OWN_ACTIVATION and THROW_A_ROCK_SINGLE_INJURY on.
//!
//! Ported in full: the standing players of the other team on the pitch (team order); none, the
//! next step. Else one use of the team's "throwARock" is spent (`use_one_of`; the THROW_A_ROCK
//! prayer the engine also removes from the set is not held: on recording dice a `Res::Prayer`
//! record for the bridge's host carry), the list is shuffled with the
//! shared `Collections` random and its first player is the target; a **D6** hits on 4 or more,
//! then a **D26** (the animation's start x). A hit: `InjuryTypeThrowARockStalling` in the mode
//! DEFENDER without an attacker (`injury::handle_rock`) and DROP_PLAYER_CONTEXT, eligible for
//! Safe Pair of Hands (Steady Footing is bypassed). `handle_command`: the next step (the step
//! never waits).
//!
//! Not carried: the report, the event, the animation.
//!
//! Unported: a hit whose injury `injury::handle_rock` does not hold (after the dice; a chainsaw
//! or a Ball & Chain target is held there).
//!
//! Payload: the home team (the team that throws).

use crate::board::{Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::{collections_shuffle, Dice, RollKind};
use crate::enums::{ApothecaryMode, ParamKey, StepId};
use crate::injury::{handle_rock, DropCtx, Injury};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::seq::{emit, Builder, Template};
use crate::stack::Entry;
use crate::state::ind;
use crate::steps::Field;

pub const HOME_TEAM: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("homeTeam", HOME_TEAM)];
pub const UNSET: &[&str] = &[];

/// `ThrowARock::build_sequence` (STEADY_FOOTING_OWN_ACTIVATION and THROW_A_ROCK_SINGLE_INJURY
/// on): THROW_A_ROCK (HOME_TEAM), HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL.
pub fn throw_a_rock(fx: &mut Fx, home_team: bool) {
    static TEMPLATE: Template = Template::new();
    emit(fx, &TEMPLATE, |seq| throw_a_rock_build(seq, home_team));
}

/// One shape; the first step takes the parameter.
pub fn throw_a_rock_build(seq: &mut Builder, home_team: bool) {
    seq.var(StepId::ThrowARock, &[(ParamKey::HomeTeam, home_team as i32)]);
    seq.add(StepId::HandleDropPlayerContext, &[]);
    seq.add(StepId::PlaceBall, &[]);
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let home_team = e.p[HOME_TEAM] != 0;
    let pos = &mut ctx.pos;
    // The other team's players on the pitch who are not prone or stunned, in team order.
    let first = if home_team { TEAM_SLOTS } else { 0 };
    let mut eligible = [NO_SLOT; TEAM_SLOTS];
    let mut n = 0;
    for s in first..first + TEAM_SLOTS {
        let s = s as Slot;
        let on_pitch = pos.board.coord(s).is_on_pitch();
        if on_pitch && pos.board.state(s).is_some_and(|st| !st.is_prone_or_stunned()) {
            eligible[n] = s;
            n += 1;
        }
    }
    if n == 0 {
        return Flow::Next;
    }
    // `use_one_of("throwARock")`: one use, when one is left; `ind::SPELL_OR_ROCK` stays while a
    // wizard or a rock has a use left.
    let t = &mut pos.turn[!home_team as usize];
    if t.rocks > 0 {
        t.rocks -= 1;
    }
    if t.wizards > 0 || t.rocks > 0 {
        t.inducements |= ind::SPELL_OR_ROCK;
    } else {
        t.inducements &= !ind::SPELL_OR_ROCK;
    }
    if D::RECORDS {
        // `remove_prayer("THROW_A_ROCK")` with the use.
        ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Prayer { home: home_team, prayer: crate::report::PRAYER_THROW_A_ROCK, add: false }));
        // (F17.2 W2) The use in the team's set.
        crate::report::inducement(&mut ctx.dice, home_team, crate::state::ity::THROW_A_ROCK, crate::report::ind_op::USE, 1, 0);
    }
    collections_shuffle(&mut eligible[..n], &mut ctx.dice);
    let target = eligible[0];
    let roll = ctx.dice.d6(RollKind::Other);
    let _x = ctx.dice.die(26, RollKind::Other);
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::ThrowAtPlayer { slot: target, roll: roll as i8, ok: roll >= 4 });
    }
    if roll < 4 {
        return Flow::Next;
    }
    let Some(injury) = crate::injury::handle_rock_in(ctx, target, ApothecaryMode::Defender) else {
        debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let context = DropCtx {
        injury: Injury { mode: ApothecaryMode::Defender, ..injury },
        end_turn: false,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

/// `set_parameter`: HOME_TEAM, not consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::HomeTeam {
        e.p[HOME_TEAM] = (p.v != 0) as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::{Coord, Path};
    use crate::injury::kind;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING, STUNNED};
    use crate::state::Position;

    fn game(seed: u64) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
        c.pos.turn[0].rocks = 1;
        c.pos.turn[0].inducements = ind::SPELL_OR_ROCK;
        c
    }

    fn step(home: bool) -> Entry {
        let mut e = Entry::new(StepId::ThrowARock);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::HomeTeam, v: home as i32 }), Recv::Pass);
        e
    }

    fn place(c: &mut Ctx<SeededDice>, s: Slot, x: i8, state: u32) {
        c.pos.board.set_coord(s, Coord::new(x, 7));
        c.pos.board.set_state(s, PState(state));
        c.pos.players[s as usize].stats[crate::state::stat::AV] = 9;
    }

    /// `no_eligible_players_returns_next`, `set_parameter_home_team_accepted`: without a
    /// standing opponent on the pitch nothing is rolled and the rock is not used; the thrower's
    /// own players and prone or stunned opponents are no targets.
    #[test]
    fn without_a_standing_opponent_nothing_happens() {
        let mut c = game(1);
        place(&mut c, 1, 5, STANDING | BIT_ACTIVE);
        place(&mut c, TEAM_SLOTS as Slot, 6, PRONE);
        place(&mut c, TEAM_SLOTS as Slot + 1, 7, STUNNED);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert_eq!((c.pos.turn[0].rocks, c.pos.turn[0].inducements), (1, ind::SPELL_OR_ROCK));
        assert!(fx.published(0).is_none());
    }

    /// `home_team_targets_away_players`, `away_team_targets_home_players`,
    /// `successful_hit_publishes_steady_footing_context` (from the switch on: DROP_PLAYER_CONTEXT
    /// of the target, mode DEFENDER), `missed_rock_does_not_publish_context`: the rock is spent;
    /// the target is the first of the shuffled list; a d6 and a d26 are rolled; a hit publishes
    /// the context of a THROW_A_ROCK result without an attacker, eligible for Safe Pair of Hands.
    #[test]
    fn the_rock_hits_the_first_shuffled_opponent_on_4_or_more() {
        let mut seen = [false; 2];
        for seed in 0..60 {
            let mut c = game(seed);
            let targets = [TEAM_SLOTS as Slot + 2, TEAM_SLOTS as Slot + 5, TEAM_SLOTS as Slot + 7];
            for (i, s) in targets.iter().enumerate() {
                place(&mut c, *s, 10 + i as i8, STANDING);
            }
            let mut d = SeededDice::new(seed);
            let mut list = targets;
            collections_shuffle(&mut list, &mut d);
            let roll = d.d6(RollKind::Other);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
            assert_eq!((c.pos.turn[0].rocks, c.pos.turn[0].inducements), (0, 0));
            if roll >= 4 {
                let p = fx.published(0).unwrap();
                assert_eq!(p.key, ParamKey::DropPlayerContext);
                let d = DropCtx::unpack(p.v).unwrap();
                assert_eq!((d.injury.defender, d.injury.mode, d.injury.attacker, d.injury.kind), (list[0], ApothecaryMode::Defender, NO_SLOT, kind::THROW_A_ROCK));
                assert!(d.eligible_for_safe_pair_of_hands && !d.end_turn && !d.already_dropped);
            } else {
                assert!(fx.published(0).is_none());
                assert_eq!(c.dice.calls, 2);
            }
            seen[(roll >= 4) as usize] = true;
        }
        assert_eq!(seen, [true, true]);
        // The away team throws at the home team; a wizard with a use left keeps the bit.
        let mut c = game(3);
        c.pos.turn[1].rocks = 2;
        c.pos.turn[1].wizards = 1;
        place(&mut c, 4, 10, STANDING | BIT_ACTIVE);
        start(&mut c, &mut step(false), &mut Box::new(Fx::new()));
        assert_eq!((c.pos.turn[1].rocks, c.pos.turn[1].inducements & ind::SPELL_OR_ROCK), (1, ind::SPELL_OR_ROCK));
    }

    /// throw_a_rock.rs (generator) `from_steady_footing_own_activation_the_rock_bypasses_it`
    /// with THROW_A_ROCK_SINGLE_INJURY: THROW_A_ROCK, HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL.
    #[test]
    fn the_sequence() {
        for home in [false, true] {
            let mut fx = Box::new(Fx::new());
            throw_a_rock(&mut fx, home);
            let s = fx.pushed();
            assert_eq!(s.iter().map(|e| e.step).collect::<Vec<_>>(), [StepId::ThrowARock, StepId::HandleDropPlayerContext, StepId::PlaceBall]);
            assert_eq!(s[0].p[HOME_TEAM], home as i16);
        }
    }
}
