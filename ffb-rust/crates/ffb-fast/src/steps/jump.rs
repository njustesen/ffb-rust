//! bb2025 `StepJump`: `ffb-engine/src/step/bb2025/move_/step_jump.rs`, the flow of the newest
//! revision (`execute_step_1121`, `leap_1121`, `handle_failure`).
//!
//! Ported: a player who is not jumping, or can no longer jump (`moves::can_still_jump`), does
//! nothing. The jump roll: one d6 against `max(2, AG + modifiers)`, the modifiers of
//! `find_declared` with nothing selected and the free modifiers not optional
//! (`moves::jump_modifier_sum`: the tackle zones unless Pogo, Prehensile Tail unless cancelled,
//! Very Long Legs, Leap by the sum). A success with no Diving Tackle player who could trip the
//! jumper clears `jumping`, publishes JUMPED and goes on. A failure, in the engine's order:
//!
//! 1. the first failure: the re-rolled action becomes JUMP; with a re-roll offer (the offer of
//!    `reroll::offer_with` with no action skill: the jump's only one, Bounding Leap, is ignored)
//!    the status becomes WAITING_FOR_RE_ROLL and the step waits (no source yet). The accept
//!    makes the team re-roll the source and runs the step again: it is used (`reroll::use_source`) and, when
//!    it works, the jump is rolled again; the decline, or a re-roll that does not work, fails;
//! 2. else, and after a failed re-roll, the fall (`handle_failure`): `jumping` cleared, the
//!    steady-footing context "fall of type DropJump" with the game's defender as its diving
//!    tackler (`injury::fall::drop_jump`), COORDINATE_FROM (the move start; on a roll of 1 none,
//!    and the jumper, with the ball he holds, goes back to the move start and the move squares
//!    are those of a walk), JUMPED, and the failure label.
//!
//! Unported: an end of turn that would skip a stalling roll for a jumper with a free skill
//! (`free_modifiers_optional`: the free skills are asked one by one; without one the jump is
//! the same), a declared Bounding Leap (jumps without modifiers), a player
//! with Consummate Professional or a skill that ignores the jump modifiers after the roll (the
//! rescue options), a successful roll an eligible Diving Tackle player could answer (the
//! opposing coach's choice), an offer `reroll::offer_with` does not decide or that only a
//! single-die skill raises (the offered skill is not held), a skill answer and a player choice,
//! and a re-roll answer while no jump re-roll is under way. Any other command waits on with
//! nothing changed, whatever the step waits for (the engine's `_ => cont()`).
//!
//! Payload: the failure label, the move start (`steps::sq_word`, 0 = none), the roll, and the
//! re-roll state with the status ([`RR`]). The flags of a jump under way (Diving Tackle, the
//! modifier skills, the free-modifier question) are never set on a ported path: `UNSET`.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId};
use crate::geom::Coord;
use crate::injury::{fall, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{can_still_jump, jump_modifier_sum, jump_tackle_pending, update_move_squares};
use crate::props::prop;
use crate::reroll::{self, action, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::move_dodge::stalling_roll_at_end_of_turn;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const MOVE_START: usize = 1;
pub const ROLL: usize = 2;
/// The re-roll state (`reroll` payload convention, shift 0) and the status above it.
pub const RR: usize = 3;
/// The status's shift in [`RR`] (3 bits, the index in [`STATUS_NAMES`] + 1, 0 = none).
const STATUS_SHIFT: u8 = reroll::BITS;

/// `Status1121` names, in their order.
pub const STATUS_NAMES: &[&str] = &["SUCCESS", "FAILURE", "WAITING_FOR_RE_ROLL", "WAITING_FOR_SKILL_USE"];
/// [`STATUS_NAMES`] index + 1.
const SUCCESS: i16 = 1;
const FAILURE: i16 = 2;
const WAITING_FOR_RE_ROLL: i16 = 3;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::square("moveStart", MOVE_START),
    Field::new("roll", ROLL, FieldKind::Int, 0),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
    Field::new("status", RR, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 3),
];
/// The keys of both JSON forms of the engine step (before and after its first run) that no
/// ported path sets.
pub const UNSET: &[&str] = &[
    "playerIdSingleUseReRoll",
    "usingDivingTackle",
    "alreadyReported",
    "usingModifierIgnoringSkillBeforeRoll",
    "usingModifierIgnoringSkill",
    "dtRerollAsked",
    "modifierChoiceOffered",
    "freeModifiersOptional",
    "selectedAgilityModifierSkills",
    "declinedAgilityModifierSkills",
    "pendingAgilityModifierSkill",
];

fn set_status(e: &mut Entry, s: i16) {
    let mask = 7 << STATUS_SHIFT;
    e.p[RR] = (e.p[RR] & !mask) | (s << STATUS_SHIFT);
}

/// `start` / `execute_step_1121`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if !pos.acting.flag(ap::JUMPING) || !can_still_jump(pos) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    // The declared Bounding Leap (resolved before the first roll) is not held.
    if pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS) {
        return Flow::Unported;
    }
    // The answer to the offer: no source (declined) or a source that does not work fails.
    if reroll::action_of(e.p[RR], 0) == action::JUMP {
        let src = reroll::source_of(e.p[RR], 0);
        let used = if src == source::NONE {
            false
        } else {
            match reroll::use_source(pos, &mut ctx.dice, src) {
                Some(used) => used,
                None => return Flow::Unported,
            }
        };
        if !used {
            return handle_failure(&mut ctx.pos, e, fx);
        }
    }
    // `free_modifiers_optional`: failing would skip a stalling roll. The free skills (Pogo's
    // property, the cancel of Prehensile Tail, Very Long Legs, Leap) then apply only when chosen
    // one by one, which is not held; a jumper with none of them jumps as before.
    match stalling_roll_at_end_of_turn(&ctx.pos, slot) {
        Some(false) => {}
        Some(true) if !has_free_jump_skill(&ctx.pos, slot) => {}
        _ => return Flow::Unported,
    }
    leap(ctx, e, fx)
}

/// The skills `find_declared` and `find_free_skills` treat as free (optional while failing would
/// skip a stalling roll): the jumper's skill that ignores tackle zones when jumping, the one that
/// cancels Prehensile Tail, Very Long Legs and Leap.
fn has_free_jump_skill(pos: &Position, slot: crate::board::Slot) -> bool {
    let p = &pos.players[slot as usize];
    p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_JUMPING)
        || p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER)
        || p.has_skill(SkillId::VeryLongLegs)
        || p.has_skill(SkillId::Leap)
}

/// The jump minimum of the acting player from the move start to his square, without a declared
/// Diving Tackle and with nothing selected.
fn minimum_roll(pos: &Position, from: Coord, to: Coord) -> i32 {
    let p = &pos.players[pos.acting.slot as usize];
    let sum = jump_modifier_sum(
        pos,
        from,
        to,
        p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_JUMPING),
        p.has_skill(SkillId::VeryLongLegs),
        false,
        p.has_skill(SkillId::Leap),
        0,
        0,
    );
    (p.stats[stat::AG] as i16 + sum).max(2) as i32
}

/// `leap_1121` for the ported paths.
fn leap<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let to = pos.board.coord(slot);
    if to == Coord::NONE {
        return Flow::Unported;
    }
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    let from = if start == Coord::NONE { to } else { start };
    let minimum = minimum_roll(pos, from, to);
    e.p[ROLL] = ctx.dice.d6(RollKind::Other) as i16;
    let pos = &mut ctx.pos;
    if reroll::skill_roll_successful(e.p[ROLL] as i32, minimum) {
        // `check_diving_tackle_1121`: an eligible tackler is always asked.
        if jump_tackle_pending(pos, from, to) {
            return Flow::Unported;
        }
        set_status(e, SUCCESS);
        crate::acting::set_jumping(pos, false);
        fx.publish(ParamKey::Jumped, 1);
        return Flow::Next;
    }
    // The rescue options are not held.
    let p = &pos.players[slot as usize];
    if p.has_skill(SkillId::ConsummateProfessional) || p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL) {
        return Flow::Unported;
    }
    set_status(e, FAILURE);
    if reroll::action_of(e.p[RR], 0) != action::JUMP {
        reroll::set_action(&mut e.p[RR], 0, action::JUMP);
        match reroll::offer_with(pos, false) {
            Offer::Unknown => return Flow::Unported,
            Offer::Asked => {
                // An offer only a single-die skill raises names that skill, which is not held.
                if reroll::has_unused_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
                    return Flow::Unported;
                }
                // (The source is the answer's: none while the step waits.)
                set_status(e, WAITING_FOR_RE_ROLL);
                return Flow::Continue;
            }
            Offer::None => {}
        }
    }
    handle_failure(pos, e, fx)
}

/// `handle_failure`.
fn handle_failure(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    crate::acting::set_jumping(pos, false);
    let tackler = if (pos.g.defender as usize) < crate::board::SLOTS { pos.g.defender } else { NO_SLOT };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Type(fall::drop_jump(tackler)).pack());
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    let from = if e.p[ROLL] > 1 {
        start
    } else {
        let slot = pos.acting.slot;
        if start != Coord::NONE && slot != NO_SLOT {
            let old = pos.board.coord(slot);
            if !pos.g.ball_moving && old != Coord::NONE && old == pos.g.ball {
                pos.g.ball = start;
            }
            pos.board.set_coord(slot, start);
        }
        if update_move_squares(pos, false).is_err() {
            return Flow::Unported;
        }
        Coord::NONE
    };
    fx.publish(ParamKey::CoordinateFrom, from.pack() as i32);
    fx.publish(ParamKey::Jumped, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `handle_command_1121`: the answer to the re-roll offer (an accept keeps the team source, a
/// decline clears it); the step runs again. Another command (a move, a follow-up, ...) changes
/// nothing and the step waits on (`_ => StepOutcome::cont()`).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // The engine's last arm answers any other command, whatever the step waits for (also the
    // pre-roll skill question, which is not held): nothing changes. (The modifier choice has no
    // fast action kind.)
    if !matches!(a.kind, act::USE_RE_ROLL | act::DECLINE_RE_ROLL | act::USE_SKILL | act::SELECT_PLAYER | act::SELECT_NONE) {
        return Flow::Continue;
    }
    if reroll::action_of(e.p[RR], 0) != action::JUMP {
        return Flow::Unported;
    }
    match a.kind {
        // A bare accept is the offered team re-roll.
        act::USE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::TEAM),
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        // The skill answer (a pending free modifier skill) and the player choice (Diving
        // Tackle) are not held.
        act::USE_SKILL | act::SELECT_PLAYER | act::SELECT_NONE => return Flow::Unported,
        _ => return Flow::Continue,
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::MoveStart => e.p[MOVE_START] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        // `Some(v)`: the payload has no word for it.
        ParamKey::UsingDivingTackle => {
            if p.v != 0 {
                return Recv::Unknown;
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{PlayerAction, StepId, TurnMode};
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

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

    const J: u8 = 3;
    const OPP: u8 = 40;

    /// An AG3 Leap player of the home team at (7, 5), jumped from (5, 5), in a regular turn
    /// with `rerolls` team re-rolls.
    fn jumper(dice: &'static [i32], rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut pos = Position::blank();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        pos.players[J as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(J, Coord::new(7, 5));
        pos.board.set_state(J, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = J;
        pos.acting.action = Some(PlayerAction::Move);
        pos.acting.set_flag(ap::JUMPING, true);
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.defender = NO_SLOT;
        pos.turn[0].rerolls = rerolls;
        Box::new(Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY })
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::Jump);
        e.p[GOTO_ON_FAILURE] = Label::STEADY_FOOTING as i16;
        e.p[MOVE_START] = crate::steps::sq_word(Coord::new(5, 5));
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|i| fx.published(i)).map(|p| (p.key, p.v)).collect()
    }

    /// step_jump.rs `not_jumping_returns_next_step`, `jumping_but_cannot_still_jump_returns_next_step`.
    #[test]
    fn not_jumping_or_unable_to_jump_is_next() {
        let mut c = jumper(&[], 0);
        let mut fx = Box::new(Fx::new());
        c.pos.acting.set_flag(ap::JUMPING, false);
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        // Without Leap and nobody prone next to him he can no longer jump.
        let mut c = jumper(&[6], 0);
        c.pos.players[J as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        // A prone player next to him: he can.
        c.pos.board.set_coord(OPP, Coord::new(8, 5));
        c.pos.board.set_state(OPP, PState(PRONE));
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// `success_clears_jumping_flag`, `success_publishes_jumped_true`,
    /// `no_tackle_zones_roll_equals_agility_succeeds`.
    #[test]
    fn a_success_clears_jumping_and_publishes_jumped() {
        let mut c = jumper(&[3], 0);
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(!c.pos.acting.flag(ap::JUMPING));
        assert_eq!(published(&fx), vec![(ParamKey::Jumped, 1)]);
        assert_eq!(e.p[ROLL], 3);
        // `high_agility_lowers_minimum_roll`: AG2 jumps on a 2, AG3 does not.
        let mut c = jumper(&[2], 0);
        c.pos.players[J as usize].stats[stat::AG] = 2;
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Next);
        let mut c = jumper(&[2], 0);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
    }

    /// `tackle_zone_at_destination_increases_minimum_roll`: one opposing tackle zone on the
    /// landing square makes 3 a failure (AG3 + 1, Leap -1 only with a sum above 1).
    #[test]
    fn a_tackle_zone_raises_the_minimum() {
        let mut c = jumper(&[3], 0);
        c.pos.board.set_coord(OPP, Coord::new(8, 6));
        c.pos.board.set_state(OPP, PState(STANDING));
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::STEADY_FOOTING));
    }

    /// `failure_goes_to_failure_label`, `failure_roll_gt_1_publishes_coordinate_from`,
    /// `failure_publishes_steady_footing_context_drop_jump`.
    #[test]
    fn a_failure_without_a_re_roll_falls() {
        let mut c = jumper(&[2], 0);
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert!(!c.pos.acting.flag(ap::JUMPING));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::SteadyFootingContext, Sfc::Type(fall::DROP_JUMP).pack()),
                (ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32),
                (ParamKey::Jumped, 1),
            ]
        );
        assert_eq!(c.pos.board.coord(J), Coord::new(7, 5));
    }

    /// `failure_roll_1_no_coordinate_from`: the jumper and his ball go back to the move start.
    #[test]
    fn a_roll_of_one_goes_back_to_the_move_start() {
        let mut c = jumper(&[1], 0);
        c.pos.g.ball = Coord::new(7, 5);
        c.pos.g.defender = OPP;
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.pos.board.coord(J), c.pos.g.ball), (Coord::new(5, 5), Coord::new(5, 5)));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::SteadyFootingContext, Sfc::Type(fall::drop_jump(OPP)).pack()),
                (ParamKey::CoordinateFrom, Coord::NONE.pack() as i32),
                (ParamKey::Jumped, 1),
            ]
        );
    }

    /// `failure_with_trr_offers_reroll_prompt`, `decline_reroll_goes_to_failure_label`,
    /// `accept_reroll_with_success_returns_next_step`.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let mut fx = Box::new(Fx::new());
        let mut c = jumper(&[2], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::JUMP, source::NONE));
        assert_eq!(e.p[RR] >> STATUS_SHIFT & 7, WAITING_FOR_RE_ROLL);
        assert!(published(&fx).is_empty());
        // Another command (a move) at the offer: the engine's last arm waits on, nothing changes.
        let mut m = e;
        assert_eq!(command(&mut c, &mut m, &Action::new(act::MOVE, 0, 0), &mut fx), Flow::Continue);
        assert!(m == e && published(&fx).is_empty());
        // So it does at a step that waits for something else (the pre-roll skill question).
        let mut m = entry();
        let before = m;
        assert_eq!(command(&mut c, &mut m, &Action::new(act::MOVE, 0, 0), &mut fx), Flow::Continue);
        assert!(m == before && published(&fx).is_empty());
        // Declined: the fall, no die, the re-roll kept.
        let mut d = e;
        assert_eq!(command(&mut c, &mut d, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 1));
        // Accepted: the re-roll is spent and the jump rolled again.
        let mut c = jumper(&[2, 4], 1);
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        // A failed re-roll falls without a second offer.
        let mut c = jumper(&[2, 2], 2);
        let mut fx = Box::new(Fx::new());
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
    }

    /// `diving_tackle_is_always_asked`: an eligible tackler next to the start is not held;
    /// `bounding_leap_ignores_modifiers_and_is_spent`: the declared Bounding Leap is not held.
    #[test]
    fn diving_tackle_and_bounding_leap_are_unported() {
        let mut c = jumper(&[6], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::DivingTackle);
        c.pos.players[OPP as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        c.pos.board.set_coord(OPP, Coord::new(4, 5));
        c.pos.board.set_state(OPP, PState(STANDING));
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Unported);
        let mut c = jumper(&[6], 0);
        c.pos.acting.set_flag(ap::JUMPS_WITHOUT_MODIFIERS, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// `set_parameter_move_start_accepted`, `set_parameter_goto_label_on_failure_accepted`.
    #[test]
    fn set_parameter_move_start_and_failure_label_accepted() {
        let mut e = Entry::new(StepId::Jump);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::GotoLabelOnFailure, Label::STEADY_FOOTING as i32), Recv::Pass);
        assert_eq!(give(ParamKey::MoveStart, Coord::new(5, 5).pack() as i32), Recv::Pass);
        assert_eq!(give(ParamKey::UsingDivingTackle, 0), Recv::Pass);
        assert_eq!(give(ParamKey::UsingDivingTackle, 1), Recv::Unknown);
        assert_eq!(e.p[..3], [Label::STEADY_FOOTING as i16, Coord::new(5, 5).pack() + 1, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
    }
}
