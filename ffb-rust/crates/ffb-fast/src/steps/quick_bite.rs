//! `StepQuickBite` (mixed, BB2020 + BB2025): `ffb-engine/src/step/mixed/step_quick_bite.rs`, in
//! full. The sequence is `seqs::quick_bite` (QUICK_BITE, HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY
//! in the mode QUICK_BITE), which `StepCatchScatterThrowIn` pushes when the catcher stands next
//! to an opponent with tackle zones and an unused Quick Bite (`canAttackOpponentForBallAfterCatch`).
//!
//! 1. No catcher (CATCHER_ID, consumed): the next step.
//! 2. Not answered yet: no ball, or no opponent next to the ball with tackle zones and an unused
//!    skill with the property (`find_adjacent_opposing_players_with_property_ext`, the squares
//!    in the engine's order): the next step. Else the opponents are the step's candidates and
//!    the step waits for the skill-use question (one candidate) or the player choice (more).
//! 3. Answered yes: the biter's Quick Bite marked used; `InjuryTypeQuickBite` of the biter on the
//!    catcher (`injury::handle_quick_bite`); its drop-player context (no end of turn, not
//!    eligible for Safe Pair of Hands, an armour break required) is published. A broken armour
//!    puts the ball on the biter's square; then on a kick-off with the ball outside the receiving
//!    half TOUCHBACK, else PLAYER_ID (the biter) and, for a biter of the active team,
//!    REVERT_END_TURN. The next step.
//! 4. Answered no: the next step.
//!
//! Commands: `UseSkill` naming a skill with the property answers for the first candidate (yes
//! or no); one naming another skill leaves the step (the engine's convention for an unhandled
//! command); `SelectPlayer` (and the QUICK_BITE player choice, which the bridge maps to it) of a
//! candidate is yes for that player, of nobody or another player no. Any other command leaves
//! the step.
//!
//! Unported: more than two candidates (the payload holds two); an injury
//! `injury::handle_quick_bite` does not hold.
//!
//! Payload: the candidates ([`IDS`], `FieldKind::PlayerPair`), the biter and the catcher (slot
//! + 1, 0 for none), the answer ([`USE`], with the phase bit [`PH_DECIDED`] when given).

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey as K, SkillId, TurnMode};
use crate::geom::FIELD_WIDTH;
use crate::injury::{handle_quick_bite, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::mark_skill_used;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const IDS: usize = 0;
pub const PLAYER: usize = 1;
pub const CATCHER: usize = 2;
pub const USE: usize = 3;
/// `Entry::phase`: the answer was given (`useSkill` is not null).
pub const PH_DECIDED: u8 = 1;

pub const FIELDS: &[Field] = &[
    Field::new("playerIds", IDS, FieldKind::PlayerPair, 0),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    Field::flag("skillUsed", USE).written(PH_DECIDED),
];
pub const UNSET: &[&str] = &[];

/// The slot of a payload word holding slot + 1; `NO_SLOT` for 0.
fn slot_of(w: i16) -> Slot {
    if w <= 0 {
        NO_SLOT
    } else {
        (w - 1) as Slot
    }
}

/// The candidates of the payload, in their order.
fn candidates(e: &Entry) -> [Slot; 2] {
    [slot_of(e.p[IDS] & 0x7f), slot_of(e.p[IDS] >> 7 & 0x7f)]
}

/// `find_adjacent_opposing_players_with_property_ext(.., false, true)`: the opponents of the
/// catcher next to `at` with tackle zones and an unused skill with the property, at most three
/// counted.
fn biters(pos: &Position, catcher: Slot) -> ([Slot; 3], usize) {
    let at = pos.g.ball;
    let mut out = [NO_SLOT; 3];
    let mut n = 0;
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || is_home_slot(s) == is_home_slot(catcher) {
            continue;
        }
        if pos.board.state(s).is_some_and(|st| st.has_tacklezones()) && pos.has_unused_prop(s, prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH) {
            if n < 3 {
                out[n] = s;
            }
            n += 1;
        }
    }
    (out, n)
}

/// `start` (`execute_step`): the position and the entry are restored when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let (pos, entry) = (ctx.pos, *e);
    let mut published = [None; 3];
    let flow = execute(ctx, e, &mut published);
    if flow == Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    } else {
        for (k, v) in published.into_iter().flatten() {
            fx.publish(k, v);
        }
    }
    flow
}

fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, published: &mut [Option<(K, i32)>; 3]) -> Flow {
    let catcher = slot_of(e.p[CATCHER]);
    if catcher == NO_SLOT {
        return Flow::Next;
    }
    if e.phase & PH_DECIDED == 0 {
        if !ctx.pos.g.ball.is_some() {
            return Flow::Next;
        }
        let (found, n) = biters(&ctx.pos, catcher);
        if n == 0 {
            return Flow::Next;
        }
        if n > 2 {
            return Flow::Unported;
        }
        // `playerIds.extend(opponents)` onto a list that is empty here.
        if e.p[IDS] != 0 {
            // (a) Only this branch writes the biters, and it leaves undecided.
            debug_assert!(false, "Quick Bite: biters stored before the decision");
            return Flow::Unported;
        }
        e.p[IDS] = (found[0] as i16 + 1) | if n == 2 { (found[1] as i16 + 1) << 7 } else { 0 };
        // The skill-use question (one) or the player choice (more).
        return Flow::Continue;
    }
    if e.p[USE] == 0 {
        return Flow::Next;
    }
    let biter = slot_of(e.p[PLAYER]);
    if biter == NO_SLOT {
        return Flow::Next;
    }
    // `ReportSkillUse(biter, Quick Bite, true, QUICK_BITE)`, before the skill is marked.
    if D::RECORDS {
        use crate::report::{su, Rep};
        ctx.dice.report(Rep::SkillUse { slot: biter, skill: SkillId::QuickBite, used: true, use_: su::QUICK_BITE, null_skill: false });
    }
    mark_skill_used(&mut ctx.pos, biter, SkillId::QuickBite);
    let Some(injury) = handle_quick_bite(ctx, biter, catcher) else {
        // (m37 round 6, class c) `handle_quick_bite` refuses a biter with Dirty Player, Lethal
        // Flight or A Sneaky Pair, the bb2016 defender properties and Dwarfen Grit, all refused
        // at entry (the biter has Quick Bite, a star rule; `entry::player_gate`).
        debug_assert!(false, "Quick Bite with Dirty Player, Lethal Flight or A Sneaky Pair is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: false,
        requires_armour_break: true,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    published[0] = Some((K::DropPlayerContext, context.pack()));
    if injury.armor_broken {
        let pos = &mut ctx.pos;
        pos.g.ball = pos.board.coord(biter);
        // The receiving half: HALF_AWAY while home plays, else HALF_HOME.
        let (lo, hi) = if pos.g.home_playing { (13, FIELD_WIDTH - 1) } else { (0, 12) };
        let b = pos.g.ball;
        let in_half = b.x >= lo && b.x <= hi && b.y >= 0 && b.y < crate::geom::FIELD_HEIGHT;
        if pos.g.turn_mode == TurnMode::Kickoff && b.is_some() && !in_half {
            published[1] = Some((K::Touchback, 1));
        } else {
            published[1] = Some((K::PlayerId, biter as i32));
            if pos.is_active_team(biter) {
                published[2] = Some((K::RevertEndTurn, 1));
            }
        }
    }
    Flow::Next
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let [first, second] = candidates(e);
    match a.kind {
        act::USE_SKILL => {
            let known = a.b >= 0 && (a.b as usize) < SkillId::COUNT;
            if !known || !crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH) {
                return Flow::Next;
            }
            if first != NO_SLOT {
                e.p[PLAYER] = first as i16 + 1;
            }
            e.p[USE] = (a.a != 0) as i16;
        }
        act::SELECT_PLAYER => {
            let s = a.a as Slot;
            let named = a.a >= 0 && a.a != NO_PLAYER && (s == first || s == second) && s != NO_SLOT;
            if named {
                e.p[PLAYER] = s as i16 + 1;
            }
            e.p[USE] = named as i16;
        }
        act::SELECT_NONE => e.p[USE] = 0,
        _ => return Flow::Next,
    }
    e.phase |= PH_DECIDED;
    start(ctx, e, fx)
}

/// `set_parameter`: CATCHER_ID, consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        K::CatcherId => {
            e.p[CATCHER] = if p.v < 0 || p.v == NO_PLAYER as i32 { 0 } else { p.v as i16 + 1 };
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::RollKind;
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::kind;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    /// The catcher (away) holding the ball at (13,7); the biters (home) at (12,6), (12,7).
    const CATCHER_SLOT: Slot = 40;
    const BITERS: [Slot; 2] = [1, 2];

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// `make_quick_bite_game(n)`: `n` home biters with an unused Quick Bite next to the away
    /// catcher, who holds the ball; home is playing.
    fn game(rolls: &'static [i32], n: usize, catcher_av: i8) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.players[CATCHER_SLOT as usize] = PlayerData::new([6, 3, 3, 4, catcher_av], SkillSet::EMPTY, PropSet::EMPTY);
        pos.board.set_coord(CATCHER_SLOT, Coord::new(13, 7));
        pos.board.set_state(CATCHER_SLOT, PState(STANDING));
        pos.g.ball = Coord::new(13, 7);
        pos.g.ball_in_play = true;
        let spots = [Coord::new(12, 6), Coord::new(12, 7)];
        for i in 0..n {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::QuickBite);
            pos.players[BITERS[i] as usize] = PlayerData::new([5, 4, 4, 6, 10], SkillSet::EMPTY, PropSet::EMPTY);
            pos.players[BITERS[i] as usize].set_skills(skills);
            pos.board.set_coord(BITERS[i], spots[i]);
            pos.board.set_state(BITERS[i], PState(STANDING | BIT_ACTIVE));
        }
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::QuickBite);
        assert_eq!(set_param(&mut e, &Param { key: K::CatcherId, v: CATCHER_SLOT as i32 }), Recv::Consumed);
        e
    }

    fn published(fx: &Fx) -> Vec<(K, i32)> {
        (0..).map_while(|n| fx.published(n)).map(|p| (p.key, p.v)).collect()
    }

    /// `start_returns_next_step` (no catcher), `no_prompt_when_no_adjacent_opponent_has_quick_bite`,
    /// a used Quick Bite and a prone biter (no tackle zones) the same.
    #[test]
    fn without_a_biter_it_goes_on() {
        let mut c = game(&[], 1, 8);
        assert_eq!(start(&mut c, &mut Entry::new(StepId::QuickBite), &mut Fx::new()), Flow::Next);
        let mut c = game(&[], 0, 8);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        let mut c = game(&[], 1, 8);
        c.pos.used[BITERS[0] as usize].insert(SkillId::QuickBite);
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
        let mut c = game(&[], 1, 8);
        c.pos.board.set_state(BITERS[0], PState(PRONE));
        assert_eq!(start(&mut c, &mut entry(), &mut Fx::new()), Flow::Next);
    }

    /// `single_opponent_offers_skill_use_prompt`, `two_opponents_offer_quick_bite_player_choice_prompt`:
    /// the step waits with the candidates.
    #[test]
    fn biters_are_asked() {
        for n in [1, 2] {
            let mut c = game(&[], n, 8);
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            // The squares in the engine's order, north then clockwise: west (12,7) before
            // north-west (12,6).
            let want = if n == 1 { [BITERS[0], NO_SLOT] } else { [BITERS[1], BITERS[0]] };
            assert_eq!(candidates(&e), want);
            assert_eq!(c.dice.1, 0);
        }
    }

    /// `handle_use_skill_false_sets_use_skill`, `declined_player_choice_sets_use_skill_false`,
    /// `handle_use_skill_ignores_wrong_skill_property` (a command naming another skill leaves
    /// the step, as the engine's port does).
    #[test]
    fn a_decline_goes_on() {
        for a in [Action::new(act::USE_SKILL, 0, SkillId::QuickBite as i16), Action::new(act::SELECT_NONE, 0, 0), Action::new(act::USE_SKILL, 1, SkillId::Block as i16)] {
            let mut c = game(&[], 1, 8);
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert!(published(&fx).is_empty());
            assert_eq!(c.dice.1, 0);
            assert!(!c.pos.used[BITERS[0] as usize].has(SkillId::QuickBite));
        }
    }

    /// `handle_use_skill_true_sets_use_skill`, `quick_bite_report_added_when_use_skill_true`,
    /// `drop_player_context_requires_armour_break_and_is_not_safe_pair_of_hands`,
    /// `revert_end_turn_published_when_attacker_on_acting_team`: the skill marked used, the bite,
    /// the context; a broken armour moves the ball to the biter and names him (REVERT_END_TURN
    /// for the active team's biter).
    #[test]
    fn a_bite_injures_and_takes_the_ball() {
        // Held: 4 + 4 against AV 9.
        let mut c = game(&[4, 4], 1, 9);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::QuickBite as i16), &mut fx), Flow::Next);
        assert!(c.pos.used[BITERS[0] as usize].has(SkillId::QuickBite));
        let p = published(&fx);
        assert_eq!(p.len(), 1);
        let d = DropCtx::unpack(p[0].1).unwrap();
        assert_eq!((d.injury.kind, d.injury.mode, d.injury.attacker, d.injury.defender), (kind::QUICK_BITE, ApothecaryMode::QuickBite, BITERS[0], CATCHER_SLOT));
        assert!(d.requires_armour_break && !d.eligible_for_safe_pair_of_hands && !d.end_turn && !d.already_dropped);
        assert_eq!(c.pos.g.ball, Coord::new(13, 7));
        // Broken: 6 + 5 against AV 8, injury 3 + 4.
        for home_playing in [true, false] {
            let mut c = game(&[6, 5, 3, 4], 1, 8);
            c.pos.g.home_playing = home_playing;
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, BITERS[0] as i16, 0), &mut fx), Flow::Next);
            assert_eq!(c.pos.g.ball, Coord::new(12, 6));
            let p = published(&fx);
            assert_eq!(p[1], (K::PlayerId, BITERS[0] as i32));
            assert_eq!(p.len(), if home_playing { 3 } else { 2 });
            if home_playing {
                assert_eq!(p[2], (K::RevertEndTurn, 1));
            }
        }
        // On a kick-off the ball outside the receiving half is a touchback.
        let mut c = game(&[6, 5, 3, 4], 1, 8);
        c.pos.g.turn_mode = TurnMode::Kickoff;
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::QuickBite as i16), &mut fx), Flow::Next);
        assert_eq!(published(&fx)[1..], [(K::Touchback, 1)]);
    }

    /// `selected_player_choice_uses_the_named_biter`.
    #[test]
    fn the_named_biter_bites() {
        let mut c = game(&[4, 4], 2, 9);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, BITERS[1] as i16, 0), &mut fx), Flow::Next);
        assert!(c.pos.used[BITERS[1] as usize].has(SkillId::QuickBite));
        assert!(!c.pos.used[BITERS[0] as usize].has(SkillId::QuickBite));
        // A player who is no candidate: no bite.
        let mut c = game(&[], 2, 9);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 7, 0), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.1, 0);
    }
}
