//! bb2025 `StepAlwaysHungry`: `ffb-engine/src/step/bb2025/ttm/step_always_hungry.rs`.
//!
//! Ported, in the engine's order:
//!
//! 1. no thrown player or no acting player: the next step;
//! 2. the Always Hungry roll, while the thrower has a skill that might eat the player to throw
//!    which the activation has not used: the team-mate action of the turn is marked used
//!    (kicked: the kick), the answered re-roll is spent first (a team re-roll with its Loner
//!    roll; declined or not available: on to the escape without a roll), one d6, 2 or more
//!    goes on to the next step; a failed first roll offers the re-roll (`reroll::offer`) and
//!    waits; with none, or after the re-roll, the escape follows;
//! 3. the escape (the skill is there and used, or the roll above failed for good): the skill
//!    is marked used (the activation's set, and the player's own when it is tracked outside
//!    the activation), the answered escape re-roll is spent first (declined or not available:
//!    the failure label), one d6, 2 or more publishes the pass result FUMBLE and goes to the
//!    success label; a failed first roll offers the re-roll for the thrown player
//!    (`reroll::other_offer`: his unused single-die skill, the team re-roll or the mascot) and
//!    waits; else the failure label;
//! 4. neither: the next step.
//!
//! Refused at the decision: every command but the two re-roll answers.
//!
//! Payload: the two labels, the thrown player (slot + 1, 0 = none), `is_kicked`, the re-roll
//! state (`reroll` payload convention, shift 0).

use crate::board::{Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::passing::TtmResult;
use crate::props::{prop, skill_props};
use crate::report::{Rep, SkillRollId};
use crate::reroll::{self, action, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{td, Position};
use crate::steps::throw_team_mate::result_value;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const GOTO_ON_SUCCESS: usize = 1;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 2;
pub const KICKED: usize = 3;
/// Bits 0 to 7: the re-roll state.
pub const RR: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::flag("isKickedPlayer", KICKED),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// The thrower's skills that might eat the player to throw and that the activation has not
/// used: the first, and whether there is a second.
fn unused_eat_skill(pos: &Position, thrower: Slot) -> (Option<SkillId>, bool) {
    let p = &pos.players[thrower as usize];
    let mut first = None;
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        if p.has_skill(s) && skill_props(s).has(prop::MIGHT_EAT_PLAYER_TO_THROW) && !pos.acting.used_skills.has(s) {
            if first.is_some() {
                return (first, true);
            }
            first = Some(s);
        }
        i += 1;
    }
    (first, false)
}

/// The answered re-roll of a roll of `slot`: spent or not. (a): the step records the team
/// re-roll only (or none, after a decline), and `use_team` is total since m37.
fn spend<D: Dice>(ctx: &mut Ctx<D>, e: &Entry, slot: Slot) -> bool {
    match reroll::source_of(e.p[RR], 0) {
        source::TEAM => {
            let used = reroll::use_team(&mut ctx.pos, &mut ctx.dice, slot);
            debug_assert!(used.is_some(), "use_team undecided");
            used.unwrap_or(false)
        }
        src => {
            debug_assert!(src == source::NONE, "a source Always Hungry never records");
            false
        }
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 {
        return Flow::Next;
    }
    let thrown = (e.p[THROWN] - 1) as Slot;
    let thrower = ctx.pos.acting.slot;
    if thrower == NO_SLOT {
        return Flow::Next;
    }
    let (unused, second) = unused_eat_skill(&ctx.pos, thrower);
    // (a): Always Hungry alone has the property
    // (`init_scatter_player::a_single_skill_has_each_ttm_property`).
    debug_assert!(!second, "two skills might eat the player to throw");
    let mut do_always_hungry = unused.is_some();
    let mut do_escape = ctx.pos.players[thrower as usize].has_prop(prop::MIGHT_EAT_PLAYER_TO_THROW) && !do_always_hungry;
    if do_always_hungry {
        let used = if e.p[KICKED] != 0 { td::KTM_USED } else { td::TTM_USED };
        ctx.pos.active_turn().set_flag(used, true);
        let rerolling = reroll::action_of(e.p[RR], 0) == action::ALWAYS_HUNGRY;
        if rerolling {
            if !spend(ctx, e, thrower) {
                do_escape = true;
                do_always_hungry = false;
            }
        }
        if do_always_hungry {
            let roll = ctx.dice.d6(RollKind::Other);
            // `ReportAlwaysHungryRoll(thrower, successful, roll, 2, reRolled, [])`.
            if D::RECORDS {
                ctx.dice.report(Rep::SkillRoll { id: SkillRollId::AlwaysHungry, slot: thrower, ok: roll >= 2, roll: roll as i8, minimum: 2, re_rolled: rerolling, other: NO_SLOT });
            }
            if roll >= 2 {
                return Flow::Next;
            }
            do_escape = true;
            if !rerolling {
                let offer = reroll::offer(&ctx.pos, action::ALWAYS_HUNGRY, false);
                debug_assert!(offer != Offer::Unknown, "an undecided offer");
                if offer == Offer::Asked {
                    reroll::set_action(&mut e.p[RR], 0, action::ALWAYS_HUNGRY);
                    reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                    }
                    return Flow::Continue;
                }
            }
        }
    }
    if !do_escape {
        return Flow::Next;
    }
    if let Some(skill) = unused {
        reroll::mark_skill_used(&mut ctx.pos, thrower, skill);
    }
    let rerolling = reroll::action_of(e.p[RR], 0) == action::ESCAPE;
    if rerolling {
        if !spend(ctx, e, thrown) {
            return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
        }
    }
    let roll = ctx.dice.d6(RollKind::Other);
    // `ReportEscapeRoll(thrown, successful, roll, 2, false, [])`.
    if D::RECORDS {
        ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Escape, slot: thrown, ok: roll >= 2, roll: roll as i8, minimum: 2, re_rolled: false, other: NO_SLOT });
    }
    if roll >= 2 {
        fx.publish(ParamKey::PassResultParam, result_value(TtmResult::Fumble));
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8));
    }
    if !rerolling {
        // (a): InitThrowTeamMate takes a team-mate, never the thrower himself.
        debug_assert!(thrown != thrower, "a thrower who throws himself");
        // `ask_for_reroll_if_available_for(thrown, ESCAPE, 2, false)` (`reroll::other_offer`):
        // the thrown player's unused single-die skill raises the offer whatever the team re-roll
        // (an accept naming it spends it in `use_team`), else the team re-roll or the mascot;
        // Pro is listed for the acting player only, and the thrown player is not acting.
        let offer = reroll::other_offer(&ctx.pos, thrown);
        debug_assert!(offer != Offer::Unknown, "an undecided offer");
        if offer == Offer::Asked {
            reroll::set_action(&mut e.p[RR], 0, action::ESCAPE);
            reroll::set_source(&mut e.p[RR], 0, source::TEAM);
            if D::RECORDS {
                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrown);
            }
            return Flow::Continue;
        }
    }
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `handle_command`: a declined re-roll clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let asked = reroll::action_of(e.p[RR], 0);
    if (asked != action::ALWAYS_HUNGRY && asked != action::ESCAPE) || reroll::source_of(e.p[RR], 0) != source::TEAM {
        return Flow::Unported;
    }
    match a.kind {
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        act::USE_RE_ROLL => {}
        _ => return Flow::Unported,
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::ThrownPlayerId => e.p[THROWN] = crate::steps::throw_team_mate::player_word(p.v),
        ParamKey::IsKickedPlayer => e.p[KICKED] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::state::SkillSet;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const FAIL: Flow = Flow::Goto(Label::EAT_TEAM_MATE);
    const OK: Flow = Flow::Goto(Label::END_THROW_TEAM_MATE);

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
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

    /// `make_game_with_always_hungry`: a thrower with the skill and a team-mate, no re-roll.
    fn game(dice: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(THROWER, Coord::new(4, 6));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(5, 6));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::AlwaysHungry);
        pos.players[THROWER as usize].set_skills(skills);
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::AlwaysHungry);
        for (key, v) in [
            (ParamKey::GotoLabelOnFailure, Label::EAT_TEAM_MATE as i32),
            (ParamKey::GotoLabelOnSuccess, Label::END_THROW_TEAM_MATE as i32),
            (ParamKey::ThrownPlayerId, MATE as i32),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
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

    fn state(e: &Entry) -> (i16, i16) {
        (reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0))
    }

    /// `no_thrown_player_returns_next_step`, `no_always_hungry_skill_returns_next_step`: no die.
    #[test]
    fn a_thrower_who_is_not_always_hungry_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::AlwaysHungry);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: 2 }), Recv::Pass);
        assert_eq!(e.p[THROWN], 3);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = 1;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert!(!c.pos.active_turn().flag(td::TTM_USED));
    }

    /// `successful_always_hungry_roll_returns_next_step`, `ttm_used_set_on_always_hungry_path`,
    /// `ktm_used_set_when_is_kicked`.
    #[test]
    fn a_roll_of_two_or_more_goes_on_and_marks_the_team_mate_action() {
        let mut c = game(&[2]);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.active_turn().flag(td::TTM_USED) && !c.pos.active_turn().flag(td::KTM_USED));
        assert!(!c.pos.acting.used_skills.has(SkillId::AlwaysHungry));
        assert_eq!(state(&e), (action::NONE, source::NONE));
        assert!(published(&fx).is_empty());

        let mut c = game(&[6]);
        let mut e = step();
        set_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 1 });
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(c.pos.active_turn().flag(td::KTM_USED) && !c.pos.active_turn().flag(td::TTM_USED));
    }

    /// `failed_roll_no_trr_goes_straight_to_escape`, `successful_escape_publishes_pass_result_fumble`:
    /// without a re-roll the escape roll follows at once; the skill is marked used.
    #[test]
    fn a_failed_roll_without_a_re_roll_goes_to_the_escape() {
        let mut c = game(&[1, 2]);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), OK);
        assert_eq!(c.dice.1, 2);
        assert!(c.pos.acting.used_skills.has(SkillId::AlwaysHungry));
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, result_value(TtmResult::Fumble))]);
        assert_eq!(state(&e), (action::NONE, source::NONE));

        let mut c = game(&[1, 1]);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), FAIL);
        assert!(published(&fx).is_empty());

        // The skill already used: the escape alone, one die.
        let mut c = game(&[6]);
        c.pos.acting.used_skills.insert(SkillId::AlwaysHungry);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), OK);
        assert_eq!(c.dice.1, 1);
        assert!(!c.pos.active_turn().flag(td::TTM_USED));
    }

    /// `failed_roll_with_trr_offers_always_hungry_reroll`, then the accepted re-roll: spent,
    /// rolled again; a second failure goes to the escape, whose failure offers again.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll_and_the_answer_is_used() {
        let mut c = game(&[1, 3]);
        c.pos.turn[0].rerolls = 2;
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(state(&e), (action::ALWAYS_HUNGRY, source::TEAM));
        assert!(!c.pos.acting.used_skills.has(SkillId::AlwaysHungry));
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 2));

        // Re-rolled and failed again: the escape roll, failed, offers the escape re-roll (the
        // turn's re-roll is marked used only by the engine's `reroll_used`, not held here: a
        // second team re-roll is offered when the turn data says so).
        let mut c = game(&[1, 1, 1]);
        c.pos.turn[0].rerolls = 2;
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let flow = command(&mut c, &mut e, &accept, &mut fx);
        assert!(c.pos.acting.used_skills.has(SkillId::AlwaysHungry));
        assert_eq!(c.dice.1, 3);
        match reroll::team_offer(&c.pos, MATE) {
            Offer::Asked => {
                assert_eq!(flow, Flow::Continue);
                assert_eq!(state(&e), (action::ESCAPE, source::TEAM));
            }
            _ => assert_eq!(flow, FAIL),
        }
    }

    /// `decline_always_hungry_reroll_falls_to_escape`: no re-roll spent, the escape roll.
    #[test]
    fn a_declined_re_roll_falls_to_the_escape() {
        let mut c = game(&[1, 4]);
        c.pos.turn[0].rerolls = 1;
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let decline = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), OK);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 2));
        assert_eq!(published(&fx), vec![(ParamKey::PassResultParam, result_value(TtmResult::Fumble))]);
    }

    /// `failed_escape_with_trr_offers_escape_reroll`, `decline_escape_reroll_gotos_failure`,
    /// and the accepted escape re-roll.
    #[test]
    fn a_failed_escape_offers_the_team_re_roll() {
        let mut c = game(&[1, 5]);
        c.pos.acting.used_skills.insert(SkillId::AlwaysHungry);
        c.pos.turn[0].rerolls = 1;
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(state(&e), (action::ESCAPE, source::TEAM));
        let mut declined = e;
        let decline = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut declined, &decline, &mut fx), FAIL);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 1));
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), OK);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));

        // A second failure after the re-roll: the failure label, no further offer.
        let mut c = game(&[1, 1]);
        c.pos.acting.used_skills.insert(SkillId::AlwaysHungry);
        c.pos.turn[0].rerolls = 2;
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), FAIL);

        // Any other command is not ported.
        let mut c = game(&[1]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    /// `ask_for_reroll_if_available_for(thrown, ESCAPE, 2, false)` for a thrown player with a
    /// single-die skill (Halfling Luck) and no team re-roll: the offer is raised; an accept
    /// naming the skill spends it and rolls again; a bare accept finds no team re-roll and the
    /// roll stands. The thrown player's Pro raises nothing (he is not acting).
    #[test]
    fn a_thrown_players_own_re_roll_skill_shapes_the_escape_offer() {
        let lucky = |dice: &'static [i32]| {
            let mut c = game(dice);
            c.pos.acting.used_skills.insert(SkillId::AlwaysHungry);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::HalflingLuck);
            c.pos.players[MATE as usize].set_skills(skills);
            c
        };
        let mut c = lucky(&[1, 4]);
        let mut fx = Box::new(Fx::new());
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(state(&e), (action::ESCAPE, source::TEAM));
        c.pos.g.named_re_roll = reroll::named::skill(SkillId::HalflingLuck);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), OK);
        assert_eq!(c.dice.1, 2);

        let mut c = lucky(&[1, 4]);
        let mut e = step();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), FAIL);
        assert_eq!(c.dice.1, 1);

        let mut c = game(&[1]);
        c.pos.acting.used_skills.insert(SkillId::AlwaysHungry);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Pro);
        c.pos.players[MATE as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut step(), &mut fx), FAIL);
    }
}
