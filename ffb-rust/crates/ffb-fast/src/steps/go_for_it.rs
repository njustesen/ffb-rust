//! bb2025 `StepGoForIt`: `ffb-engine/src/step/bb2025/move_/step_go_for_it.rs`.
//!
//! Ported: the choice of which of the sequence's two steps runs (`GO_FOR_IT_AFTER_BLOCK`
//! against `ball_and_chain_gfi`), the no-rush exit, and a rush roll that succeeds, with the
//! second roll of a jump.
//!
//! The rush of a BLITZ (the block of a blitz) uses up the blitz and counts one square first.
//!
//! A failed first roll (`reroll.rs`), in the engine's order:
//!
//! 1. the re-rolled action becomes RUSH;
//! 2. an unused Sure Feet in a REGULAR or BLITZ turn mode is used without asking (marked used;
//!    its result is not read), the source becomes Sure Feet, and one more d6 is rolled at once;
//! 3. else, with a re-roll offer, the source becomes the team re-roll and the step waits, the
//!    failed roll kept. A decline clears the source: the fall. An accept clears the roll, uses
//!    the team re-roll (the Loner roll) and, when that works, rolls one more d6;
//! 4. else the fall.
//!
//! A failed second roll falls. The fall: END_TURN and the steady-footing context "fall of type
//! DropGFI" are published and the step goes to its failure label.
//!
//! The skill that ignores the rush modifiers after the roll (Swift as the Breeze), unused, on
//! a roll that succeeds without modifiers: where Sure Feet would re-roll, its dialog comes
//! first (the re-rolled action cleared, the step waits); the team re-roll dialog lists it; after
//! a failed re-roll its dialog is raised. Used (USE_SKILL true), the rush passes and the skill
//! is marked used; refused, the source becomes Sure Feet or none. Any other command runs the
//! step again (the engine's last arm).
//!
//! The fall of a jumper (`fail_gfi`): he goes back to the square he left
//! (`update_player_and_ball_position`) with the ball he holds; COORDINATE_FROM none after
//! END_TURN.
//!
//! A jumping BLITZ (12-27): the second roll repeats the step with the re-rolled action
//! cleared, so it counts the square again, as the engine does.
//!
//! Unported: an offer `reroll::offer` does not decide, a failed rush of no acting player, and a
//! step whose `ball_and_chain_gfi` is not known while it matters (see below).
//!
//! Payload: the failure label, second go for it, the move start (0 = none), the roll, the
//! re-roll state ([`RR`]), the skill's answer ([`USING`]).
//! `ball_and_chain_gfi` is not in the engine step's JSON, so it lives in `Entry::phase`:
//! [`BUILT`] is set when a sequence gives the step its failure label, [`BALL_AND_CHAIN`] by
//! BALL_AND_CHAIN_GFI. An entry without [`BUILT`] was loaded from JSON and may be either of the
//! two steps.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, TurnMode};
use crate::geom::Coord;
use crate::injury::{fall, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_next_move_going_for_it, minimum_roll_gfi};
use crate::props::prop;
use crate::reroll::{self, action, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::ap;
#[cfg(test)]
use crate::state::stat;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const SECOND_GO_FOR_IT: usize = 1;
/// The move start as `steps::sq_word` (0 = none).
pub const MOVE_START: usize = 2;
pub const ROLL: usize = 3;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 4;
/// `using_modifier_ignoring_skill`: 0 = `None`, 1 = `Some(false)`, 2 = `Some(true)`.
pub const USING: usize = 5;

/// `Entry::phase`: a sequence built the entry, so [`BALL_AND_CHAIN`] is known.
pub const BUILT: u8 = 1;
/// `Entry::phase`: `ball_and_chain_gfi`.
pub const BALL_AND_CHAIN: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("secondGoForIt", SECOND_GO_FOR_IT),
    Field::square("moveStart", MOVE_START),
    Field::new("roll", ROLL, FieldKind::Int, 0),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
    // The engine writes the key only while it holds a value.
    Field::flag("usingModifierIgnoringSkill", USING).plus_one(),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `start` / `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let after_block = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::GO_FOR_IT_AFTER_BLOCK);
    let known = e.phase & BUILT != 0;
    if known && after_block != (e.phase & BALL_AND_CHAIN != 0) {
        return Flow::Next;
    }
    let re_rolled = reroll::action_of(e.p[RR], 0);
    if pos.acting.action == Some(PlayerAction::Blitz) && re_rolled == action::NONE {
        // Which of the two steps this is decides whether it counts the square. (The second
        // roll of a jump counts it again, as in the engine: its repeat clears the re-rolled
        // action.)
        if !known {
            return Flow::Unported;
        }
        pos.set_blitz_used(true);
        pos.acting.current_move += 1;
        let rush = is_next_move_going_for_it(pos);
        pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    }
    let ma = if slot == NO_SLOT { 4 } else { pos.ma(slot) as i16 };
    if !pos.acting.flag(ap::GOES_FOR_IT) || pos.acting.current_move <= ma {
        return Flow::Next;
    }
    // Which of the two steps this is decides whether it rolls.
    if !known {
        return Flow::Unported;
    }
    // The answer to the offer: no source (declined) or a source that does not work falls; not
    // when the skill that ignores the rush modifiers is used.
    if re_rolled == action::RUSH && e.p[USING] != 2 {
        let src = reroll::source_of(e.p[RR], 0);
        let used = if src == source::NONE {
            false
        } else {
            super::re_rolled(reroll::use_source(pos, &mut ctx.dice, src))
        };
        if !used {
            return fail_gfi(ctx, e, fx);
        }
    }
    rush(ctx, e, fx)
}

/// `rush`: the roll (kept while the step waits), and what follows it.
fn rush<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if e.p[ROLL] == 0 {
        e.p[ROLL] = ctx.dice.d6(RollKind::Rush) as i16;
    }
    if slot == NO_SLOT {
        // The modifiers of no player; the failure is not held.
        if reroll::skill_roll_successful(e.p[ROLL] as i32, 2) && !pos.acting.flag(ap::JUMPING) {
            if D::RECORDS {
                let re_rolled = reroll::action_of(e.p[RR], 0) == action::RUSH && reroll::source_of(e.p[RR], 0) != source::NONE;
                ctx.dice.report(crate::report::Rep::Roll {
                    id: crate::report::RollId::GoForIt,
                    slot,
                    ok: true,
                    roll: e.p[ROLL] as i8,
                    minimum: 2,
                    re_rolled,
                    mods: 0,
                });
            }
            return Flow::Next;
        }
        return Flow::Unported;
    }
    let minimum = minimum_roll_gfi(pos) as i32;
    // The skill that ignores the rush modifiers: it counts when the roll succeeds without
    // modifiers; once chosen it passes the rush (marked used).
    let ignoring = ignoring_skill(pos, e.p[ROLL] as i32);
    let using = e.p[USING];
    if let (Some(skill), 2) = (ignoring, using) {
        reroll::mark_skill_used(pos, slot, skill);
        // `ReportSkillUse(player, skill, true, PASS_RUSH_WITHOUT_MODIFIERS)`.
        if D::RECORDS {
            use crate::report::{su, Rep};
            ctx.dice.report(Rep::SkillUse { slot, skill, used: true, use_: su::PASS_RUSH_WITHOUT_MODIFIERS, null_skill: false });
        }
    }
    let pos = &mut ctx.pos;
    let ignored = ignoring.is_some() && using == 2;
    let ok = ignored || reroll::skill_roll_successful(e.p[ROLL] as i32, minimum);
    // `ReportGoForItRoll`, while the skill's answer is not held.
    if D::RECORDS && using == 0 {
        let re_rolled = reroll::action_of(e.p[RR], 0) == action::RUSH && reroll::source_of(e.p[RR], 0) != source::NONE;
        let mods = crate::moves::gfi_modifier_bits(pos);
        ctx.dice.report(crate::report::Rep::Roll {
            id: crate::report::RollId::GoForIt,
            slot,
            ok,
            roll: e.p[ROLL] as i8,
            minimum: minimum as i8,
            re_rolled,
            mods,
        });
    }
    if ok {
        let ma = pos.ma(slot) as i16;
        if pos.acting.flag(ap::JUMPING) && e.p[SECOND_GO_FOR_IT] == 0 && pos.acting.current_move > ma + 1 {
            e.p[SECOND_GO_FOR_IT] = 1;
            // The re-rolled action and the skill's answer are cleared; the source stays.
            e.p[USING] = 0;
            reroll::set_action(&mut e.p[RR], 0, action::NONE);
            e.p[ROLL] = 0;
            return Flow::Repeat;
        }
        return Flow::Next;
    }
    if reroll::action_of(e.p[RR], 0) != action::RUSH {
        reroll::set_action(&mut e.p[RR], 0, action::RUSH);
        // `find_skill_reroll_source_regular_or_blitz`: Sure Feet, used without asking.
        if let Some(skill) = sure_feet(pos) {
            // The skill that ignores the modifiers, not answered yet: its dialog first, the
            // re-rolled action cleared.
            if using == 0 && ignoring.is_some() {
                reroll::set_action(&mut e.p[RR], 0, action::NONE);
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                }
                return Flow::Continue;
            }
            // The result of `use_reroll` is not read.
            let _ = super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, skill));
            reroll::set_source(&mut e.p[RR], 0, reroll::source_of_skill(skill));
            e.p[USING] = 0;
            e.p[ROLL] = 0;
            return rush(ctx, e, fx);
        }
        // (The re-roll dialog lists the skill too; a bare skill answer keeps the roll.)
        match reroll::offer(pos, action::RUSH, false) {
            // (m37 r6, class a) `reroll::offer` decides every offer since m37: no offer.
            Offer::Unknown => debug_assert!(false, "reroll::offer undecided"),
            Offer::Asked => {
                reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                if D::RECORDS {
                    crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
                    // With the modifier-ignoring skill the engine shows the dialog a second
                    // time, the skill listed (step_go_for_it.rs :362-366).
                    if ignoring.is_some() {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
                    }
                }
                return Flow::Continue;
            }
            Offer::None => {}
        }
    } else if using == 0 && ignoring.is_some() {
        // The re-rolled rush failed on its modifiers only: the skill's dialog.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
        }
        return Flow::Continue;
    }
    fail_gfi(ctx, e, fx)
}

/// `find_skill_reroll_source_regular_or_blitz(RUSH)`: an unused Sure Feet in a REGULAR or
/// BLITZ turn mode.
fn sure_feet(pos: &crate::state::Position) -> Option<crate::enums::SkillId> {
    if matches!(pos.g.turn_mode, TurnMode::Regular | TurnMode::Blitz) {
        reroll::unused_action_skill(pos, action::RUSH)
    } else {
        None
    }
}

/// The dialog of a waiting step (the legal list's dialog rule): `(re-roll dialog, skill)`.
/// The re-roll dialog (the re-rolled action RUSH with a source, the offer still open) lists
/// the skill that ignores the rush modifiers as its modifying skill when it counts (the client
/// sends only its use); without the re-roll dialog the skill's own dialog asks yes or no.
pub fn dialog(pos: &crate::state::Position, e: &Entry) -> (bool, Option<crate::enums::SkillId>) {
    let ignoring = if e.p[USING] == 0 && pos.acting.slot != NO_SLOT { ignoring_skill(pos, e.p[ROLL] as i32) } else { None };
    let re_roll = reroll::action_of(e.p[RR], 0) == action::RUSH
        && reroll::source_of(e.p[RR], 0) != source::NONE
        && reroll::offer(pos, action::RUSH, false) == Offer::Asked;
    (re_roll, ignoring)
}

/// The acting player's skill that ignores the rush modifiers after the roll (the first in skill
/// order, unused by him and in the activation), when `roll` succeeds without modifiers.
fn ignoring_skill(pos: &crate::state::Position, roll: i32) -> Option<crate::enums::SkillId> {
    let slot = pos.acting.slot as usize;
    let p = &pos.players[slot];
    if !reroll::skill_roll_successful(roll, 2) || !p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_RUSH_MODIFIER_AFTER_ROLL) {
        return None;
    }
    let mut i = 0;
    while i < crate::enums::SkillId::COUNT {
        let s = crate::enums::SkillId::ALL[i];
        i += 1;
        if p.has_skill(s)
            && crate::props::skill_props(s).has(prop::CAN_CHOOSE_TO_IGNORE_RUSH_MODIFIER_AFTER_ROLL)
            && !pos.used[slot].has(s)
            && !pos.acting.used_skills.has(s)
        {
            return Some(s);
        }
    }
    None
}

/// `fail_gfi`.
fn fail_gfi<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    fx.publish(ParamKey::EndTurn, 1);
    // A jumper goes back to the square he left (`update_player_and_ball_position`), with the
    // ball he holds; COORDINATE_FROM none.
    if pos.acting.flag(ap::JUMPING) {
        let slot = pos.acting.slot;
        if e.p[MOVE_START] != 0 && slot != NO_SLOT {
            let to = crate::steps::word_sq(e.p[MOVE_START]);
            let old = pos.board.coord(slot);
            if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
                pos.g.ball = to;
            }
            pos.board.set_coord(slot, to);
        }
        fx.publish(ParamKey::CoordinateFrom, Coord::NONE.pack() as i32);
    }
    if e.phase & BALL_AND_CHAIN != 0 {
        pos.acting.set_flag(ap::FELL_FROM_RUSH, true);
    }
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Type(fall::GFI).pack());
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `handle_command`: an accepted offer clears the roll, a declined one the source; the answer
/// to the dialog of the skill that ignores the rush modifiers is not held; any other command
/// (a move) changes nothing. Then the step runs again: with the offer open, a command that is
/// no answer uses the recorded source on the kept roll.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::USE_RE_ROLL => e.p[ROLL] = 0,
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        act::USE_SKILL => {
            if a.b < 0 || a.b as usize >= crate::enums::SkillId::COUNT {
                return Flow::Unported;
            }
            let ignores = crate::props::skill_props(crate::enums::SkillId::ALL[a.b as usize])
                .has(prop::CAN_CHOOSE_TO_IGNORE_RUSH_MODIFIER_AFTER_ROLL);
            // The answer to the skill's dialog (or to the re-roll dialog that lists it): a
            // refusal sets the source to Sure Feet when there is one.
            if ignores {
                e.p[USING] = if a.a != 0 { 2 } else { 1 };
                if a.a == 0 {
                    let src = sure_feet(&ctx.pos).map_or(source::NONE, reroll::source_of_skill);
                    reroll::set_source(&mut e.p[RR], 0, src);
                }
            }
        }
        _ => {}
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => {
            e.p[GOTO_ON_FAILURE] = p.v as i16;
            e.phase |= BUILT;
        }
        ParamKey::BallAndChainGfi => {
            if p.v != 0 {
                e.phase |= BALL_AND_CHAIN;
            } else {
                e.phase &= !BALL_AND_CHAIN;
            }
        }
        ParamKey::MoveStart => e.p[MOVE_START] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, SkillId, StepId, Weather};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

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

    fn ctx(rolls: &'static [i32]) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.players[3].stats[stat::MA] = 6;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c
    }

    fn first() -> Entry {
        let mut e = Entry::new(StepId::GoForIt);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::STEADY_FOOTING as i32 });
        e
    }

    fn second() -> Entry {
        let mut e = first();
        set_param(&mut e, &Param { key: ParamKey::BallAndChainGfi, v: 1 });
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn no_rush_needed_draws_nothing() {
        let mut c = ctx(&[]);
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        // going for it, but the move is still within the MA
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 6;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn a_rush_rolls_once_in_the_first_step_only() {
        let mut c = ctx(&[2]);
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[ROLL], 2);
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    #[test]
    fn a_ball_and_chain_player_rolls_in_the_second_step() {
        let mut c = ctx(&[6]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(prop::GO_FOR_IT_AFTER_BLOCK));
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// DUMP_OFF_PASS_BLOCK (m37, decided: roll_mechanic.rs
    /// `no_pro_but_team_re_rolls_in_a_dump_off_pass_block`): no prohibiting mode, so the
    /// playing team's re-roll is offered after the die; without one the rush fails.
    #[test]
    fn a_failed_rush_with_an_undecided_offer_is_unported_after_the_die() {
        let mut c = ctx(&[1, 1]);
        c.pos.g.turn_mode = crate::enums::TurnMode::DumpOffPassBlock;
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut first()), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 1);
        c.pos.turn[0].rerolls = 1;
        assert_eq!(run(&mut c, &mut first()), Flow::Continue);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `failed_gfi_no_reroll_goes_to_failure_label` and `fail_gfi`: END_TURN, the context of
    /// the DropGFI fall, the failure label; the Ball and Chain step notes the fall.
    #[test]
    fn a_failed_rush_without_a_re_roll_falls() {
        let fallen = |c: &mut Ctx<Fixed>, e: &mut Entry| {
            c.pos.g.home_playing = true;
            c.pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
            c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
            c.pos.acting.current_move = 7;
            let mut fx = Box::new(Fx::new());
            let flow = start(c, e, &mut fx);
            (flow, fx.published(0), fx.published(1))
        };
        let mut c = ctx(&[1]);
        let (flow, a, b) = fallen(&mut c, &mut first());
        assert_eq!(flow, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(a, Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(b, Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::GFI).pack() }));
        assert!(!c.pos.acting.flag(ap::FELL_FROM_RUSH));
        // Ball and Chain: the second step.
        let mut c = ctx(&[1]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[3].set_skills(skills);
        let (flow, ..) = fallen(&mut c, &mut second());
        assert_eq!(flow, Flow::Goto(Label::STEADY_FOOTING));
        assert!(c.pos.acting.flag(ap::FELL_FROM_RUSH));
        // A jumper goes back; the skill that ignores the rush modifiers does not count on a 1.
        let mut c = ctx(&[1]);
        c.pos.players[3].set_temp_props({
            let mut s = crate::props::PropSet::EMPTY;
            let p = prop::CAN_CHOOSE_TO_IGNORE_RUSH_MODIFIER_AFTER_ROLL;
            s.0[p.0 as usize >> 6] |= 1 << (p.0 as usize & 63);
            s
        });
        assert_eq!(fallen(&mut c, &mut first()).0, Flow::Goto(Label::STEADY_FOOTING));
    }

    /// `jumping_fail_moves_player_to_move_start`, `jumping_fail_at_ma_plus_one_still_moves_player_back`
    /// (slann v underworld seed 13 of the self-play, a jumping BLITZ_MOVE): the jumper goes back
    /// to the move start with the ball he holds, COORDINATE_FROM none after END_TURN.
    #[test]
    fn a_failed_rush_of_a_jumper_goes_back_to_the_move_start() {
        for (current, ball) in [(8, false), (7, true)] {
            let mut c = ctx(&[1]);
            c.pos.g.home_playing = true;
            c.pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
            c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
            c.pos.acting.set_flag(ap::JUMPING, true);
            c.pos.acting.current_move = current;
            if ball {
                c.pos.g.ball = Coord::new(5, 5);
            }
            let mut e = first();
            set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(3, 3).pack() as i32 });
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::STEADY_FOOTING));
            assert_eq!(c.pos.board.coord(3), Coord::new(3, 3));
            assert_eq!(c.pos.g.ball == Coord::new(3, 3), ball);
            assert_eq!(
                (fx.published(0), fx.published(1), fx.published(2)),
                (
                    Some(Param { key: ParamKey::EndTurn, v: 1 }),
                    Some(Param { key: ParamKey::CoordinateFrom, v: Coord::NONE.pack() as i32 }),
                    Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::GFI).pack() })
                )
            );
        }
    }

    /// engine: step_go_for_it.rs::moles_under_the_pitch_raises_the_rush_minimum: a Rush of 2
    /// succeeds without the prayer and fails with Moles under the Pitch held by the opposing
    /// team (minimum 3); the prayer of the rusher's own team changes nothing.
    #[test]
    fn moles_under_the_pitch_raises_the_rush_minimum() {
        // `moles` is indexed home 0 / away 1; the rusher (slot 3) is a home player.
        for (moles, next) in [([false, false], true), ([false, true], false), ([true, false], true)] {
            let mut c = ctx(&[2]);
            c.pos.g.home_playing = true;
            c.pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
            c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
            c.pos.acting.current_move = 10;
            c.pos.g.moles = moles;
            let flow = run(&mut c, &mut first());
            assert_eq!(flow == Flow::Next, next, "{moles:?}");
        }
    }

    /// A rushing home player in a regular home turn with `rerolls` team re-rolls.
    fn rushing(rolls: &'static [i32], rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = ctx(rolls);
        c.pos.g.home_playing = true;
        c.pos.turn[0].rerolls = rerolls;
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        c
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, kind: u8) -> Flow {
        let mut fx = Box::new(Fx::new());
        command(c, e, &Action::new(kind, 0, 0), &mut fx)
    }

    /// `failed_gfi_with_sure_feet_auto_rerolls` and `sure_feet_reroll_marks_skill_used`: Sure
    /// Feet re-rolls at once, without a prompt, and is marked; a second failure falls.
    #[test]
    fn sure_feet_re_rolls_without_asking() {
        let sure_feet = |rolls| {
            let mut c = rushing(rolls, 2);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::SureFeet);
            c.pos.players[3].set_skills(skills);
            c
        };
        let mut c = sure_feet(&[1, 2]);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!((e.p[ROLL], c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 2, 2));
        assert_eq!(reroll::action_of(e.p[RR], 0), action::RUSH);
        assert_eq!(reroll::source_of(e.p[RR], 0), source::SURE_FEET);
        assert!(c.pos.acting.used_skills.has(SkillId::SureFeet) && c.pos.used[3].has(SkillId::SureFeet));
        // The second failure falls: no team re-roll after the skill's.
        let mut c = sure_feet(&[1, 1]);
        assert_eq!(run(&mut c, &mut first()), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 2));
        // Used this turn: the team re-roll is offered instead.
        let mut c = sure_feet(&[1]);
        c.pos.used[3].insert(SkillId::SureFeet);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
        // Outside REGULAR and BLITZ the skill is not used on its own; it still raises the prompt
        // (with an empty bank too), and a bare accept means the team re-roll.
        let mut c = sure_feet(&[1]);
        c.pos.turn[0].rerolls = 0;
        c.pos.g.turn_mode = TurnMode::Kickoff;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// The accept that names "Drive Bonus ReRoll" (`steps::command`, `reroll::named`): the
    /// drive bonus re-roll is spent, not the Leader's; without one nothing is spent and the
    /// rush fails; StepBlockRoll, which reads the name itself, hands back.
    #[test]
    fn the_named_drive_bonus_accept_spends_the_drive_bonus_re_roll() {
        use crate::enums::LeaderState;
        let named = Action::new(act::USE_RE_ROLL, reroll::named::DRIVE_BONUS as i16, 0);
        let mut c = rushing(&[1, 3], 2);
        c.pos.turn[0].leader_state = LeaderState::Available;
        c.pos.turn[0].rerolls_pump_up_the_crowd_one_drive = 1;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::command(&mut c, &mut e, &named, &mut fx), Flow::Next);
        let t = &c.pos.turn[0];
        assert_eq!((t.rerolls, t.rerolls_pump_up_the_crowd_one_drive, t.leader_state), (1, 0, LeaderState::Available));
        assert_eq!((c.dice.main_calls(), c.pos.g.named_re_roll), (2, reroll::named::NONE));
        // No drive bonus re-roll: the named source spends nothing, the rush fails.
        let mut c = rushing(&[1], 2);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::command(&mut c, &mut e, &named, &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.main_calls(), c.pos.g.named_re_roll), (2, 1, reroll::named::NONE));
        // A step that reads the name itself, a value that is no name: handed back, nothing
        // left set.
        let mut c = rushing(&[1], 2);
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::command(&mut c, &mut Entry::new(StepId::BlockRoll), &named, &mut fx), Flow::Unported);
        let other = Action::new(act::USE_RE_ROLL, 2, 0);
        assert_eq!(crate::steps::command(&mut c, &mut first(), &other, &mut fx), Flow::Unported);
        assert_eq!(c.pos.g.named_re_roll, reroll::named::NONE);
    }

    /// `failed_gfi_with_trr_issues_prompt`, `handle_command_reroll_accept_triggers_fresh_roll`,
    /// `handle_command_reroll_decline_fails`.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let mut c = rushing(&[1, 3], 2);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        // The failed roll is kept while the step waits.
        assert_eq!((e.p[ROLL], reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (1, action::RUSH, source::TEAM));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Next);
        assert_eq!((e.p[ROLL], c.dice.main_calls(), c.pos.turn[0].rerolls), (3, 2, 1));
        // A second failure falls.
        let mut c = rushing(&[1, 1], 2);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        // Declined: the fall, nothing spent, no die.
        let mut c = rushing(&[1], 2);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        // Another command (a move, END_TURN: `_ => execute_step`) spends the recorded team
        // re-roll on the kept roll, which fails again: the fall, no die.
        for kind in [act::END_TURN, act::MOVE] {
            let mut c = rushing(&[1], 2);
            let mut e = first();
            assert_eq!(run(&mut c, &mut e), Flow::Continue);
            assert_eq!(answer(&mut c, &mut e, kind), Flow::Goto(Label::STEADY_FOOTING));
            assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 1));
        }
        // The skill that ignores the rush modifiers, used on a 1: it does not count, the fall
        // (the recorded team re-roll is not spent).
        let mut c = rushing(&[1], 2);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        let skill = SkillId::SwiftAsTheBreeze as i16;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, skill), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, e.p[USING]), (1, 2, 2));
    }

    /// Swift as the Breeze: a 2 in a blizzard (minimum 3) succeeds without the modifiers.
    fn breeze(rolls: &'static [i32], sure_feet: bool) -> Box<Ctx<Fixed>> {
        let mut c = rushing(rolls, 2);
        c.pos.g.weather = Weather::Blizzard;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SwiftAsTheBreeze);
        if sure_feet {
            skills.insert(SkillId::SureFeet);
        }
        c.pos.players[3].set_skills(skills);
        c
    }

    fn use_breeze(c: &mut Ctx<Fixed>, e: &mut Entry, used: bool) -> Flow {
        let mut fx = Box::new(Fx::new());
        command(c, e, &Action::new(act::USE_SKILL, used as i16, SkillId::SwiftAsTheBreeze as i16), &mut fx)
    }

    /// The team re-roll dialog lists the skill: used, the rush passes on the same roll and the
    /// skill is marked; nothing is spent.
    #[test]
    fn swift_as_the_breeze_passes_the_rush_from_the_re_roll_dialog() {
        let mut c = breeze(&[2], false);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(reroll::source_of(e.p[RR], 0), source::TEAM);
        assert_eq!(use_breeze(&mut c, &mut e, true), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        assert!(c.pos.acting.used_skills.has(SkillId::SwiftAsTheBreeze));
        // Refused: no Sure Feet, no source: the fall.
        let mut c = breeze(&[2], false);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(use_breeze(&mut c, &mut e, false), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        // Used before: no dialog of its own; the team re-roll dialog as for anyone.
        let mut c = breeze(&[2], false);
        c.pos.acting.used_skills.insert(SkillId::SwiftAsTheBreeze);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(use_breeze(&mut c, &mut e, true), Flow::Goto(Label::STEADY_FOOTING));
    }

    /// With Sure Feet the skill's dialog comes first (the re-rolled action cleared); a refusal
    /// lets Sure Feet re-roll; a failed re-roll that would pass without modifiers asks again;
    /// another command asks again.
    #[test]
    fn swift_as_the_breeze_is_asked_before_sure_feet() {
        let mut c = breeze(&[2, 4], true);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::NONE);
        assert_eq!(use_breeze(&mut c, &mut e, false), Flow::Next);
        assert_eq!((c.dice.main_calls(), e.p[USING]), (2, 0));
        assert!(c.pos.acting.used_skills.has(SkillId::SureFeet));
        // The Sure Feet roll fails on the modifiers only: asked again, then used.
        let mut c = breeze(&[2, 2], true);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(use_breeze(&mut c, &mut e, false), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::RUSH);
        assert_eq!(use_breeze(&mut c, &mut e, true), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
        // Refused twice: Sure Feet is used, no source: the fall.
        let mut c = breeze(&[2, 2], true);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(use_breeze(&mut c, &mut e, false), Flow::Continue);
        assert_eq!(use_breeze(&mut c, &mut e, false), Flow::Goto(Label::STEADY_FOOTING));
        // A move at the skill's dialog: the step runs again and asks again, no die.
        let mut c = breeze(&[2], true);
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::MOVE), Flow::Continue);
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// The rush of a blitz's block counts its square once: not again when the offer is answered.
    #[test]
    fn an_answered_blitz_rush_does_not_count_the_square_again() {
        let mut c = rushing(&[1, 2], 1);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 6;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(c.pos.acting.current_move, 7);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Next);
        assert_eq!((c.pos.acting.current_move, c.pos.turn[0].rerolls), (7, 0));
    }

    /// A Loner's failed roll for the team re-roll falls without a second rush roll.
    #[test]
    fn a_failed_loner_roll_falls() {
        let mut c = rushing(&[1, 2], 1);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Loner);
        c.pos.players[3].set_skills(skills);
        c.pos.players[3].loner = 3;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
    }

    #[test]
    fn a_jump_past_the_ma_rolls_twice() {
        let mut c = ctx(&[4, 5]);
        c.pos.acting.set_flag(ap::GOES_FOR_IT | ap::JUMPING, true);
        c.pos.acting.current_move = 8;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Repeat);
        assert_eq!((e.p[SECOND_GO_FOR_IT], e.p[ROLL]), (1, 0));
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[ROLL], 5);
    }

    #[test]
    fn a_loaded_entry_is_unported_only_when_a_rush_is_due() {
        let mut c = ctx(&[]);
        let mut e = Entry::new(StepId::GoForIt);
        e.p[GOTO_ON_FAILURE] = Label::STEADY_FOOTING as i16;
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        c.pos.acting.current_move = 7;
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn the_block_of_a_blitz_counts_a_square_and_uses_the_blitz() {
        // step_go_for_it.rs `execute_step` :159-169. Within the MA: no roll.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 3;
        assert_eq!(run(&mut c, &mut first()), Flow::Next);
        assert_eq!(c.pos.acting.current_move, 4);
        c.pos.g.home_playing = true;
        assert!(c.pos.active_turn().flag(crate::state::td::BLITZ_USED));
        assert_eq!(c.pos.active_turn().blitzing, 3);
        assert_eq!(c.dice.main_calls(), 0);
        // The step of the other kind changes nothing.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 6;
        assert_eq!(run(&mut c, &mut second()), Flow::Next);
        assert_eq!(c.pos.acting.current_move, 6);
        // At the MA the block is a rush.
        c.pos.acting.set_flag(ap::GOES_FOR_IT, true);
        let mut c2 = ctx(&[3]);
        c2.pos.acting = c.pos.acting;
        assert_eq!(run(&mut c2, &mut first()), Flow::Next);
        assert_eq!((c2.pos.acting.current_move, c2.dice.main_calls()), (7, 1));
        // A loaded entry: unported before anything changes.
        let mut c = ctx(&[]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::GoForIt)), Flow::Unported);
        assert_eq!(c.pos.acting.current_move, 0);
        // A jumping blitzer past MA + 1: the square is counted at each of the two rolls (the
        // repeat clears the re-rolled action), as in the engine.
        let mut c = ctx(&[4, 5]);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.set_flag(ap::JUMPING, true);
        c.pos.acting.current_move = 7;
        let mut e = first();
        assert_eq!(run(&mut c, &mut e), Flow::Repeat);
        assert_eq!(c.pos.acting.current_move, 8);
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!((c.pos.acting.current_move, c.dice.main_calls()), (9, 2));
    }

    /// `set_parameter(MOVE_START)`: every square is held, square (0, 0) too (`sq_word`), and
    /// none is 0.
    #[test]
    fn the_move_start_is_stored_with_zero_for_none() {
        let mut e = first();
        let give = |e: &mut Entry, c: Coord| set_param(e, &Param { key: ParamKey::MoveStart, v: c.pack() as i32 });
        assert_eq!(give(&mut e, Coord::new(4, 5)), Recv::Pass);
        assert_eq!(e.p[MOVE_START], Coord::new(4, 5).pack() + 1);
        assert_eq!(give(&mut e, Coord::NONE), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
        assert_eq!(give(&mut e, Coord::new(0, 0)), Recv::Pass);
        assert_eq!(crate::steps::word_sq(e.p[MOVE_START]), Coord::new(0, 0));
    }
}
