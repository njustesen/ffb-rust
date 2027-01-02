//! bb2025 `StepThrowTeamMate`: `ffb-engine/src/step/bb2025/ttm/step_throw_team_mate.rs` with the
//! hook of `skill_behaviour/bb2025/throw_team_mate_behaviour.rs` (`execute_hook`; the hook runs
//! for every thrower, whatever his skills), on the newest revision (BULLSEYE_SCATTER_CHOICE and
//! BALLISTA_RE_ROLL_OFFERED on).
//!
//! Ported: the throw of a team-mate. The acting player has passed and is the thrower, a
//! concession is no longer possible, the team's throw of the turn is used; one d6 against the
//! distance and the pass modifiers of a team-mate throw (`passing::ttm_modifiers`); a throw
//! that is not accurate is offered a re-roll once (the team re-roll); PASS_RESULT goes out and
//! the sequence goes on. A declined offer publishes the first result without a die. A kicked
//! team-mate (`kicked`) is the same roll: the re-rolled action is KICK_TEAM_MATE and the team's
//! kick of the turn is used.
//!
//! A thrower's unused The Ballista raises the offer as its re-roll skill (BALLISTA_RE_ROLL_OFFERED);
//! the recorded source stays the team re-roll. An accept that names the drive bonus re-roll
//! spends it (`steps::command`).
//!
//! Unported, each at its branch: an offer `reroll::offer_with` does not decide; every command but the
//! answer to the offer.
//!
//! Payload: the thrown player's state (the `PlayerState` id, 0 = none; stored, never read by
//! the step), one word with the re-roll state, `thrown_player_has_ball`, `kicked` and the pass
//! result (`PassOutcome` discriminant + 1, 0 = none), and the thrown player (slot + 1).

use crate::board::{NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::passing::{evaluate_ttm, ttm_distance, ttm_modifiers, TtmResult};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, td};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const THROWN_STATE: usize = 0;
/// Bits 0 to 7: the re-roll state (`reroll` payload convention, shift 0). Bit 8:
/// `thrown_player_has_ball`. Bit 9: `kicked`. Bits 10 and 11: the pass result + 1.
pub const RR: usize = 1;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 2;

pub const F_HAS_BALL: i16 = 1 << 8;
pub const F_KICKED: i16 = 1 << 9;
const RESULT_SHIFT: u8 = 10;
const RESULT_MASK: i16 = 3 << RESULT_SHIFT;

/// `step_json::pass_result` by `PassOutcome` discriminant + 1 (the three a team-mate throw of
/// BB2025 gives); the first entry stands for "none".
pub const PASS_RESULT_NAMES: &[&str] = &["", "ACCURATE", "INACCURATE", "FUMBLE"];

pub const FIELDS: &[Field] = &[
    Field::new("thrownPlayerState", THROWN_STATE, FieldKind::State, 0),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
    Field::bit("thrownPlayerHasBall", RR, 8),
    Field::bit("isKickedPlayer", RR, 9),
    Field::new("passResult", RR, FieldKind::Names(PASS_RESULT_NAMES), 0).packed(RESULT_SHIFT, 2),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
];
/// `usingBullseye` is written only once it is answered, which the newest revision never does
/// in this step.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "usingBullseye"];

/// The `PassResultParam` value of a result: the `PassOutcome` discriminant.
pub const fn result_value(r: TtmResult) -> i32 {
    r as i32
}

// The receivers of the team-mate throw family (m37, UNPORTED_SITES.md class (a)): every fast
// publisher of these keys gives a value the payload holds (a slot or `NO_PLAYER`, a
// `PlayerState`, a `PassOutcome` discriminant), so another value is a fault of the fast core:
// debug builds stop on it, release builds read the plain default.

/// Stops a debug build on a parameter value no fast publisher gives. Not in this crate's unit
/// tests: their probes (`interest`, `seqs`) hand every kind every value on purpose.
#[inline]
pub fn bad_value(what: &'static str) {
    if cfg!(all(debug_assertions, not(test))) {
        panic!("{}", what);
    }
}

/// A published player id as the payload word `slot + 1` (0 = none: `NO_PLAYER`, which is
/// `NO_SLOT`).
#[inline]
pub fn player_word(v: i32) -> i16 {
    if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        if v != NO_PLAYER as i32 {
            bad_value("a player id no fast publisher gives");
        }
        0
    }
}

/// A published `PlayerState` as a payload word ([`state_word`]); none: 0.
#[inline]
pub fn state_word_of(v: i32) -> i16 {
    match state_word(v) {
        Some(w) => w,
        None => {
            bad_value("a player state no fast publisher gives");
            0
        }
    }
}

/// A published PASS_RESULT: the `PassOutcome` discriminant, 0 to 2 (another: FUMBLE).
#[inline]
pub fn pass_result_of(v: i32) -> i32 {
    if (0..=2).contains(&v) {
        v
    } else {
        bad_value("a pass result no fast publisher gives");
        result_value(TtmResult::Fumble)
    }
}

fn set_result(e: &mut Entry, v: i32) {
    e.p[RR] = e.p[RR] & !RESULT_MASK | ((v as i16 + 1) << RESULT_SHIFT);
}

/// `handle_pass_result`: the stored result, FUMBLE without one.
fn pass_result(e: &Entry, fx: &mut Fx) -> Flow {
    let stored = (e.p[RR] & RESULT_MASK) >> RESULT_SHIFT;
    fx.publish(ParamKey::PassResultParam, if stored == 0 { result_value(TtmResult::Fumble) } else { stored as i32 - 1 });
    Flow::Next
}

/// `start` (`execute_step`: the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // A kick re-rolls KICK_TEAM_MATE and spends the kick of the turn.
    let kicked = e.p[RR] & F_KICKED != 0;
    let rerolled = if kicked { action::KICK_TEAM_MATE } else { action::THROW_TEAM_MATE };
    pos.acting.set_flag(ap::HAS_PASSED, true);
    pos.g.thrower = pos.acting.slot;
    pos.g.concession_possible = false;
    pos.active_turn().set_flag(if kicked { td::KTM_USED } else { td::TTM_USED }, true);
    // `hideDialog`, before the re-roll answer is taken.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let answered = reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, rerolled);
    // (a): `use_source_of` is total since m37.
    debug_assert!(answered != Answered::Unknown, "an undecided re-roll");
    let first = match answered {
        // Declined, or the re-roll did not work: the first result stands.
        Answered::Failed | Answered::Unknown => return pass_result(e, fx),
        Answered::ReRoll => false,
        Answered::First => true,
    };
    let thrower = pos.acting.slot;
    if thrower == NO_SLOT {
        return Flow::Next;
    }
    let Some(distance) = ttm_distance(pos.board.coord(thrower), pos.g.pass_coordinate) else {
        return Flow::Next;
    };
    // `ttm_mechanic.modifier_sum` (the distance) and the factory's modifiers.
    let modifier_sum = distance + ttm_modifiers(pos, thrower);
    let roll = ctx.dice.d6(RollKind::Other);
    let can_pass = pos.players[thrower as usize].can_pass;
    let result = evaluate_ttm(can_pass, pos, thrower, roll, modifier_sum);
    set_result(e, result_value(result));
    // `ReportThrowTeamMateRoll(thrower, successful, roll, minimum, reRolled, modifiers, distance,
    // thrown, result, kick)`: the minimum is `2 + modifier_sum`.
    if D::RECORDS {
        use crate::report::{pass_mod::result as r, ttm_mod as m};
        let code = match result {
            TtmResult::Complete => r::ACCURATE,
            TtmResult::Inaccurate => r::INACCURATE,
            TtmResult::Fumble => r::FUMBLE,
        };
        let thrown = e.p[THROWN] as u64 & 0xff;
        let mods = crate::passing::ttm_modifier_bits(pos, thrower)
            | thrown << m::THROWN_SHIFT
            | if distance == 1 { m::SHORT_PASS } else { 0 }
            | code << m::RESULT_SHIFT
            | if kicked { m::KICKED } else { 0 };
        let ok = result != TtmResult::Fumble;
        let rec = crate::report::Rep::Roll { id: crate::report::RollId::ThrowTeamMate, slot: pos.g.thrower, ok, roll: roll as i8, minimum: (2 + modifier_sum) as i8, re_rolled: !first, mods };
        ctx.dice.report(rec);
    }
    let pos = &mut ctx.pos;
    if result != TtmResult::Complete && first && can_pass {
        // `get_unused_reroll_source_ignoring` (BALLISTA_RE_ROLL_OFFERED): the thrower's unused
        // The Ballista is the re-roll skill of the offer; the recorded source stays the team
        // re-roll, which a bare accept spends.
        let p = &pos.players[thrower as usize];
        let ballista = p.has_skill(SkillId::TheBallista)
            && !pos.used[thrower as usize].has(SkillId::TheBallista)
            && !pos.acting.used_skills.has(SkillId::TheBallista);
        let offer = reroll::offer_with(pos, ballista);
        debug_assert!(offer != Offer::Unknown, "an undecided offer");
        if offer == Offer::Asked {
            reroll::set_action(&mut e.p[RR], 0, rerolled);
            reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
            }
            return Flow::Continue;
        }
    }
    pass_result(e, fx)
}

/// `handle_command`: a declined offer clears the source (the action stays); the step runs
/// again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed. (GOTO_LABEL_ON_FAILURE is stored by the engine for
/// another edition and is in no JSON.)
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerId => e.p[THROWN] = player_word(p.v),
        ParamKey::ThrownPlayerState => e.p[THROWN_STATE] = state_word_of(p.v),
        ParamKey::ThrownPlayerHasBall => e.p[RR] = e.p[RR] & !F_HAS_BALL | if p.v != 0 { F_HAS_BALL } else { 0 },
        ParamKey::IsKickedPlayer => e.p[RR] = e.p[RR] & !F_KICKED | if p.v != 0 { F_KICKED } else { 0 },
        ParamKey::PassResultParam => set_result(e, pass_result_of(p.v)),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PICKED_UP, STANDING};
    use crate::reroll::source;
    use crate::rules::act;
    use crate::state::{stat, Position};

    const THROWER: Slot = 1;
    const MATE: Slot = 2;

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// A thrower with PA 5 at (10,7), the team-mate picked up next to him, a quick throw to
    /// (12,7); `rerolls` team re-rolls.
    fn game(dice: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.concession_possible = true;
        pos.players[THROWER as usize].stats[stat::PA] = 5;
        pos.players[THROWER as usize].can_pass = true;
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(PICKED_UP | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        pos.acting.action = Some(PlayerAction::ThrowTeamMate);
        pos.g.pass_coordinate = Coord::new(12, 7);
        pos.turn[0].rerolls = rerolls;
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::ThrowTeamMate).with(THROWN, MATE as i16 + 1)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `evaluate_ttm_pass_bb2025`: a 6 or the passing value after modifiers is accurate, a 1 or
    /// a modified 1 fumbles, a player who cannot pass fumbles.
    #[test]
    fn the_throw_is_evaluated_as_the_engine_does() {
        let c = game(&[], 0);
        let eval = |roll, mods| evaluate_ttm(true, &c.pos, THROWER, roll, mods);
        assert_eq!(eval(6, 3), TtmResult::Complete);
        assert_eq!(eval(5, 0), TtmResult::Complete);
        assert_eq!(eval(5, 1), TtmResult::Inaccurate);
        assert_eq!(eval(2, 0), TtmResult::Inaccurate);
        assert_eq!(eval(2, 1), TtmResult::Fumble);
        assert_eq!(eval(1, -3), TtmResult::Fumble);
        assert_eq!(evaluate_ttm(false, &c.pos, THROWER, 6, 0), TtmResult::Fumble);
    }

    /// An accurate throw: the flags, one die, PASS_RESULT, the next step; no offer.
    #[test]
    fn an_accurate_throw_publishes_its_result() {
        let mut c = game(&[5], 1);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 0)]);
        assert!(c.pos.acting.flag(ap::HAS_PASSED));
        assert_eq!(c.pos.g.thrower, THROWER);
        assert!(!c.pos.g.concession_possible);
        assert!(c.pos.turn[0].flag(td::TTM_USED));
        assert_eq!(c.dice.1, 1);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::NONE);
    }

    /// A throw that is not accurate is offered the team re-roll; declined, the first result
    /// goes out without another die; accepted, the second throw stands and the re-roll is spent.
    #[test]
    fn an_inaccurate_throw_is_offered_a_re_roll_once() {
        let mut c = game(&[3], 1);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::THROW_TEAM_MATE, source::TEAM));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 1)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));

        let mut c = game(&[3, 1], 1);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 2)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        // Without a re-roll the result goes out at once.
        let mut c = game(&[3], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 1)]);
    }

    /// A tackle zone on the thrower adds one: a 5 is no longer accurate. A player who cannot
    /// pass fumbles and is offered nothing.
    #[test]
    fn the_modifiers_and_a_missing_passing_stat_count() {
        let mut c = game(&[5], 0);
        c.pos.board.set_coord(40, Coord::new(10, 8));
        c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 1)]);

        let mut c = game(&[4], 1);
        c.pos.players[THROWER as usize].can_pass = false;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 2)]);
    }

    /// engine: step_throw_team_mate.rs::a_superb_throw_asks_no_bullseye_from_the_switch_on (the
    /// newest-revision half): a Bullseye thrower's superb throw asks nothing and publishes
    /// PASS_RESULT complete. (The engine's unhandled Bullseye answer is a command fast does not
    /// take: Unported.)
    #[test]
    fn a_superb_throw_asks_no_bullseye() {
        let mut c = game(&[6], 1);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Bullseye);
        c.pos.players[THROWER as usize].set_skills(skills);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, result_value(TtmResult::Complete))]);
        assert_eq!(c.dice.1, 1);
        assert_eq!(command(&mut c, &mut e, &Action::new(crate::rules::act::USE_SKILL, 1, SkillId::Bullseye as i16), &mut fx), Flow::Unported);
    }

    /// engine: `ktm_used_set_on_kicked_throw`, and `declined_reroll_keeps_rerolled_action_and_does_not_reroll`
    /// for a kick: the kick of the turn is used (not the throw), the offer re-rolls
    /// KICK_TEAM_MATE; declined, the first result goes out without another die; accepted, the
    /// second roll stands.
    #[test]
    fn a_kick_uses_the_kick_of_the_turn_and_re_rolls_kick_team_mate() {
        let kick = || {
            let mut e = step();
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 1 }), Recv::Pass);
            e
        };
        let mut c = game(&[5], 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut kick(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 0)]);
        assert!(c.pos.turn[0].flag(td::KTM_USED) && !c.pos.turn[0].flag(td::TTM_USED));

        let mut c = game(&[3], 1);
        let mut e = kick();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::KICK_TEAM_MATE, source::TEAM));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 1)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));

        let mut c = game(&[3, 6], 1);
        let mut e = kick();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 0)]);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
    }

    /// Out of range: nothing is rolled or published.
    #[test]
    fn out_of_range_rolls_nothing() {
        let mut c = game(&[], 1);
        c.pos.g.pass_coordinate = Coord::new(25, 7);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert!(published(&fx).is_empty());
        assert!(c.pos.turn[0].flag(td::TTM_USED));
    }

    /// engine: throw_team_mate_behaviour.rs (BALLISTA_RE_ROLL_OFFERED, `ask_for_reroll_if_available_with_messages`
    /// with the thrower's unused re-roll skill): an unused The Ballista raises the offer without
    /// a team re-roll, with the team re-roll recorded as the source; a used one does not.
    #[test]
    fn an_unused_ballista_raises_the_offer() {
        for used in [false, true] {
            let mut c = game(&[3], 0);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::TheBallista);
            c.pos.players[THROWER as usize].set_skills(skills);
            if used {
                c.pos.used[THROWER as usize].insert(SkillId::TheBallista);
            }
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            if used {
                assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
                assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 1)]);
            } else {
                assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
                assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::THROW_TEAM_MATE, source::TEAM));
            }
        }
    }

    /// The accept naming the drive bonus re-roll (`steps::command`): the team re-roll use
    /// spends the drive bonus source and the throw is rolled again.
    #[test]
    fn a_drive_bonus_accept_spends_the_drive_bonus() {
        let mut c = game(&[3, 6], 1);
        c.pos.turn[0].reroll_show_star_one_drive = 1;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let named = Action::new(act::USE_RE_ROLL, reroll::named::DRIVE_BONUS as i16, 0);
        assert_eq!(crate::steps::command(&mut c, &mut e, &named, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, 0)]);
        assert_eq!((c.pos.turn[0].rerolls, c.pos.turn[0].reroll_show_star_one_drive, c.dice.1), (0, 0, 2));
    }

    #[test]
    fn the_parameters_are_stored_and_pass() {
        let mut e = Entry::new(StepId::ThrowTeamMate);
        for (key, v) in [
            (ParamKey::ThrownPlayerId, MATE as i32),
            (ParamKey::ThrownPlayerState, 0x110),
            (ParamKey::ThrownPlayerHasBall, 1),
            (ParamKey::PassResultParam, 1),
            (ParamKey::GotoLabelOnFailure, 3),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!(e.p, [state_word(0x110).unwrap(), F_HAS_BALL | 2 << RESULT_SHIFT, MATE as i16 + 1, 0, 0, 0]);
    }
}
