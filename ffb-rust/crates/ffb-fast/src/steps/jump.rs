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
//! `free_modifiers_optional` (computed at the first leap and kept): failing would skip a stalling
//! roll. The free skills (Pogo's property, Very Long Legs, Leap) then count only when selected.
//! A failed roll first asks for the one unused free skill that lowers the minimum, when the roll
//! succeeds with them all (`ask_for_free_modifier_skill`, a skill use dialog: the step waits
//! with the skill pending, status WAITING_FOR_SKILL_USE); the answer naming it puts it among
//! the selected or the declined skills and judges the kept roll again, without a re-roll. A
//! declined free skill fails the jump on purpose; else the re-roll offer as above.
//!
//! The declared Bounding Leap (`jumpsWithoutModifiers`, resolved once before the first roll: in
//! use while the player's skill that ignores the jump modifiers is unused, kept as
//! `usingModifierIgnoringSkillBeforeRoll`): the roll is against `max(2, AG)` with no modifier
//! and nothing asked about the free skills; the first failure is re-rolled at once (the skill is
//! the jump's re-roll source and is still unused), a second one falls; the skill is marked used
//! at the end of the leap, either way.
//!
//! With the free modifiers optional the skill that cancels Prehensile Tail (Pogo) cancels it
//! only when selected (m37 r5, `minimum_with`).
//!
//! (m37 r9) Diving Tackle on a leap (`check_diving_tackle_1121`): after a successful roll with
//! an eligible tackler next to the move start ([`eligible_jump_tacklers`]; not for a jumper who
//! cancels it) the opposing coach is always asked (the DIVING_TACKLE player choice, status
//! WAITING_FOR_SKILL_USE with no skill pending). When the +2 would trip the jumper and nothing
//! was offered for it yet, first the free skill question with the +2, else the re-roll offer
//! (`dtRerollAsked`; its accept rolls again without spending a re-roll, its decline keeps the
//! roll). The answer makes the chosen player the defender; an accepted tackle re-reads the kept
//! roll with the +2 (USING_DIVING_TACKLE published once). On a failed roll the modifiers of the
//! free skill question and the options count a Diving Tackle still pending. A single-die skill's
//! offer is the "TRR" offer (a bare accept the team re-roll, an accept naming the skill spends
//! it).
//!
//! (m37 r11) Swift as the Breeze (`canChooseToIgnoreJumpModifierAfterRoll`): a failed kept roll
//! the unused skill would save (it succeeds against `max(2, AG)`, below the minimum with the
//! pending Diving Tackle) is asked with the re-roll modifier choice whatever re-roll is left (also
//! after a used re-roll, and at the Diving Tackle question), `modifierChoiceOffered` then set.
//! Its option (`act::RE_ROLL_MODIFIER_CHOICE` naming the skill, [`modifier_option`]) sets
//! `usingModifierIgnoringSkill`: the step runs again without a roll, the skill is marked used and
//! the jump succeeds (the Diving Tackle question still comes, it no longer trips the jumper).
//!
//! With two free skills to ask about, the first in the player's list is asked
//! (`Players::skill_before`, m37 r12). Unported, with the free modifiers optional: several
//! skills with Pogo's property or that cancel Prehensile Tail. Always: a failed roll of a player with Consummate Professional (refused at entry), a
//! player choice outside the Diving Tackle wait, a modifier choice the open dialog does not
//! offer, and a re-roll answer while no jump re-roll is under way (all refused at the decision).
//! A skill answer that does not name the pending free skill, and any other command, wait on with
//! nothing changed, whatever the step waits for (the engine's `_ => cont()`).
//!
//! Payload: the failure label, the move start (`steps::sq_word`, 0 = none), the roll with the
//! pending free skill, `usingDivingTackle`, `alreadyReported` and `dtRerollAsked` ([`ROLL`]), the
//! re-roll state with the status, `freeModifiersOptional`, the Bounding Leap in use,
//! `modifierChoiceOffered` and `usingModifierIgnoringSkill` ([`RR`]), the selected and the
//! declined free skill.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId};
use crate::geom::Coord;
use crate::injury::{fall, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{adjacent_with_tacklezones, can_still_jump, jump_modifier_sum, jump_tackle_pending, update_move_squares};
use crate::props::prop;
use crate::reroll::{self, action, source, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::move_dodge::stalling_roll_at_end_of_turn;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const MOVE_START: usize = 1;
/// Bits 0-2 the roll; from [`PENDING_SHIFT`] the pending free modifier skill + 1 (8 bits).
pub const ROLL: usize = 2;
const ROLL_MASK: i16 = 7;
const PENDING_SHIFT: u8 = 3;
/// The re-roll state (`reroll` payload convention, shift 0), the status above it and
/// `freeModifiersOptional` above that ([`FMO_SHIFT`]: 0 not yet known, 1 false, 2 true).
pub const RR: usize = 3;
/// The status's shift in [`RR`] (3 bits, the index in [`STATUS_NAMES`] + 1, 0 = none).
const STATUS_SHIFT: u8 = reroll::BITS;
const FMO_SHIFT: u8 = STATUS_SHIFT + 3;
/// `usingModifierIgnoringSkillBeforeRoll` (the declared Bounding Leap in use), one bit in [`RR`].
const IGNORE_SHIFT: u8 = FMO_SHIFT + 2;
/// (m37 r9) `modifierChoiceOffered`, one bit in [`RR`].
const MCO_SHIFT: u8 = IGNORE_SHIFT + 1;
/// (m37 r11) `usingModifierIgnoringSkill` (Swift as the Breeze chosen in the re-roll modifier
/// choice), the top bit of [`RR`].
const SWIFT_SHIFT: u8 = MCO_SHIFT + 1;
const _: () = assert!(SWIFT_SHIFT == 15);
/// (m37 r9) `usingDivingTackle` + 1 (0 = none, 1 = false, 2 = true), two bits of [`ROLL`] above
/// the pending skill.
const DT_SHIFT: u8 = PENDING_SHIFT + 8;
/// (m37 r9) `alreadyReported` (the Diving Tackle's use reported and USING_DIVING_TACKLE
/// published), a bit of [`ROLL`].
const REPORTED_SHIFT: u8 = DT_SHIFT + 2;
/// (m37 r9) `dtRerollAsked`, a bit of [`ROLL`].
const DT_ASKED_SHIFT: u8 = REPORTED_SHIFT + 1;
/// The pending free skill's bits in [`ROLL`].
const PENDING_MASK: i16 = 0xff << PENDING_SHIFT;
/// The selected free modifier skill + 1 (the engine's list holds one at most here).
pub const SELECTED: usize = 4;
/// The declined free modifier skill + 1.
pub const DECLINED: usize = 5;

/// `Status1121` names, in their order.
pub const STATUS_NAMES: &[&str] = &["SUCCESS", "FAILURE", "WAITING_FOR_RE_ROLL", "WAITING_FOR_SKILL_USE"];
/// [`STATUS_NAMES`] index + 1.
const SUCCESS: i16 = 1;
const FAILURE: i16 = 2;
const WAITING_FOR_RE_ROLL: i16 = 3;
const WAITING_FOR_SKILL_USE: i16 = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::square("moveStart", MOVE_START),
    Field::new("roll", ROLL, FieldKind::Int, 0).packed(0, 3),
    Field::new("pendingAgilityModifierSkill", ROLL, FieldKind::Skill, 0).plus_one().packed(PENDING_SHIFT, 8),
    reroll::action_field(RR, 0),
    reroll::source_field_named(RR, 0, SOURCE_NAMES),
    Field::new("status", RR, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 3),
    Field::new("freeModifiersOptional", RR, FieldKind::Bool, 0).plus_one().packed(FMO_SHIFT, 2),
    Field::flag("usingModifierIgnoringSkillBeforeRoll", RR).packed(IGNORE_SHIFT, 1),
    Field::flag("modifierChoiceOffered", RR).packed(MCO_SHIFT, 1),
    Field::flag("usingModifierIgnoringSkill", RR).packed(SWIFT_SHIFT, 1),
    Field::new("usingDivingTackle", ROLL, FieldKind::Bool, 0).plus_one().packed(DT_SHIFT, 2),
    Field::flag("alreadyReported", ROLL).packed(REPORTED_SHIFT, 1),
    Field::flag("dtRerollAsked", ROLL).packed(DT_ASKED_SHIFT, 1),
    Field::new("selectedAgilityModifierSkills", SELECTED, FieldKind::SkillList, 0).plus_one(),
    Field::new("declinedAgilityModifierSkills", DECLINED, FieldKind::SkillList, 0).plus_one(),
];
/// (m37 r10) The step's `reRollSource` names (index + 1, three bits): the step itself records
/// only "TRR" ([`source::TEAM`]) or nothing; an accept that names its source is recorded as
/// the command named it (`setReRollSource(command source)`), which it holds while it waits
/// again (the Diving Tackle question after a re-rolled leap: m37s_r9_jump, heuristic 78577,
/// "Drive Bonus ReRoll"). No skill re-rolls a jump, so the codes of the shared list's skills are
/// free for the composed names a command gives.
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Drive Bonus ReRoll", "Team Mascot", "Pro", "Mascot TRR", "Pro TRR", "Mascot Drive Bonus"];

/// The [`SOURCE_NAMES`] value the engine step records for an accept whose command named `n`
/// (`reroll::named`; NONE: the bare accept, "TRR"); `None` for a name the list does not hold
/// (a skill's, the other compositions).
pub fn recorded_source(n: u16) -> Option<i16> {
    use reroll::named;
    let names: [u16; 7] = [
        named::TEAM_RE_ROLL,
        named::DRIVE_BONUS,
        named::TEAM_MASCOT,
        named::PRO_ALONE,
        named::TEAM_MASCOT | named::PART_TEAM,
        named::PRO_ALONE | named::PART_TEAM,
        named::TEAM_MASCOT | named::PART_DRIVE_BONUS,
    ];
    if n == named::NONE {
        return Some(source::TEAM);
    }
    names.iter().position(|&v| v == n).map(|i| i as i16 + 1)
}

/// The keys of both JSON forms of the engine step (before and after its first run) that no
/// ported path sets: the single-use re-roll's player.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// (m37 r11) `usingModifierIgnoringSkill`: the after-roll modifier-ignoring skill (Swift as the
/// Breeze) was chosen in the re-roll modifier choice.
#[inline]
fn swift(e: &Entry) -> bool {
    (e.p[RR] >> SWIFT_SHIFT) & 1 == 1
}

fn set_swift(e: &mut Entry) {
    e.p[RR] |= (1u16 << SWIFT_SHIFT) as i16;
}

/// (m37 r9) `usingDivingTackle`: `None` before the opposing coach answered.
pub fn using_dt(e: &Entry) -> Option<bool> {
    match (e.p[ROLL] >> DT_SHIFT) & 3 {
        0 => None,
        1 => Some(false),
        _ => Some(true),
    }
}

fn set_using_dt(e: &mut Entry, v: bool) {
    e.p[ROLL] = (e.p[ROLL] & !(3 << DT_SHIFT)) | ((1 + v as i16) << DT_SHIFT);
}

#[inline]
fn bit(w: i16, shift: u8) -> bool {
    (w >> shift) & 1 == 1
}

fn status(e: &Entry) -> i16 {
    (e.p[RR] >> STATUS_SHIFT) & 7
}

/// (m37 r9) The step waits for the opposing coach's Diving Tackle player choice
/// (`waiting_for_diving_tackle`, as the engine's `init_from` derives it: no answer yet, the status
/// WAITING_FOR_SKILL_USE and no free skill pending).
pub fn waiting_for_diving_tackle(e: &Entry) -> bool {
    using_dt(e).is_none() && status(e) == WAITING_FOR_SKILL_USE && pending(e).is_none()
}

/// (m37 r9) The players `find_eligible_jump_tacklers(from, to)` names for the acting player, as
/// a set of slots (the Diving Tackle player choice of a leap): opponents next to `from` with
/// tackle zones and `canAttemptToTackleJumpingPlayer`, not the thrower (nor, during a dump-off,
/// the defender), not pinned, and under `divingTackleLeavingTzOnly` not next to `to`.
pub fn eligible_jump_tacklers(pos: &Position, from: Coord, to: Coord) -> u64 {
    let a = pos.acting.slot;
    let mut set = 0u64;
    if a == NO_SLOT || from == Coord::NONE {
        return set;
    }
    let leaving_only = pos.g.options & crate::state::opt::DIVING_TACKLE_LEAVING_TZ_ONLY != 0;
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || crate::board::is_home_slot(s) == crate::board::is_home_slot(a) {
            continue;
        }
        let Some(st) = pos.board.state(s) else { continue };
        if !st.has_tacklezones() || !pos.players[s as usize].has_prop(prop::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER) {
            continue;
        }
        if s == pos.g.thrower || (pos.g.turn_mode == crate::enums::TurnMode::DumpOff && s == pos.g.defender) {
            continue;
        }
        if st.is_pinned() || (leaving_only && c.is_adjacent(to)) {
            continue;
        }
        set |= 1 << s;
    }
    set
}

/// (m37 r9) The squares of the leap: the move start (the player's square when none) and his
/// square.
pub fn jump_squares(pos: &Position, e: &Entry) -> (Coord, Coord) {
    let to = if pos.acting.slot == NO_SLOT { Coord::NONE } else { pos.board.coord(pos.acting.slot) };
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    (if start == Coord::NONE { to } else { start }, to)
}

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
    // The answer to the offer: no source (declined) or a source that does not work fails.
    // (m37 r9) Not after the opposing coach's Diving Tackle answer, nor after the re-roll asked
    // before it (`dtRerollAsked`): the engine uses no re-roll there (`execute_step_1121`
    // :285-293), and a decline judges the kept roll again.
    let rerolled = reroll::action_of(e.p[RR], 0) == action::JUMP;
    if rerolled && using_dt(e).is_none() && !bit(e.p[ROLL], DT_ASKED_SHIFT) {
        let src = reroll::source_of(e.p[RR], 0);
        // (m37 r10) A source here is the one just accepted ("TRR"): a recorded name
        // ([`SOURCE_NAMES`] past the first) is set only after its use, while the step waits
        // again, and the waits after a re-roll do not use one (the guard above).
        debug_assert!(src <= source::TEAM, "a recorded name used again");
        let used = if src == source::NONE {
            false
        } else {
            super::re_rolled(reroll::use_source(pos, &mut ctx.dice, src))
        };
        if !used {
            return handle_failure(&mut ctx.pos, e, fx);
        }
    }
    // The Bounding Leap declaration, resolved once before the first roll: in use when the
    // player still has the unused skill that ignores the jump modifiers.
    let pos = &mut ctx.pos;
    if (e.p[RR] >> STATUS_SHIFT) & 7 == 0
        && pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS)
        && reroll::has_unused_skill_with(pos, pos.acting.slot, prop::CAN_IGNORE_JUMP_MODIFIERS)
    {
        e.p[RR] |= 1 << IGNORE_SHIFT;
        // `ReportSkillUse(player, the skill, true, PASS_JUMP_WITHOUT_MODIFIERS)` (Bounding Leap,
        // the one skill with the property, as `spend_bounding_leap` holds).
        if D::RECORDS {
            use crate::report::{su, Rep};
            let slot = pos.acting.slot;
            ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::BoundingLeap, used: true, use_: su::PASS_JUMP_WITHOUT_MODIFIERS, null_skill: false });
        }
    }
    // `leap_1121` :386-394: the die is rolled before the Diving Tackle answer (or with the
    // declared Bounding Leap in use), on a re-roll with a source, or at the first leap and after
    // the re-roll offer while no re-roll was asked before the Diving Tackle.
    let re_rolled = rerolled && reroll::source_of(e.p[RR], 0) != source::NONE;
    let st = status(e);
    let roll = (using_dt(e).is_none() || ignoring(e))
        && (re_rolled || ((st == 0 || st == WAITING_FOR_RE_ROLL) && !bit(e.p[ROLL], DT_ASKED_SHIFT)));
    leap(ctx, e, fx, roll)
}

/// The declared Bounding Leap is in use (`use_ignore_modifier_skill`).
#[inline]
fn ignoring(e: &Entry) -> bool {
    (e.p[RR] >> IGNORE_SHIFT) & 1 == 1
}

/// The end of `leap_1121` with the declared Bounding Leap in use: the player's skill that
/// ignores the jump modifiers is marked used.
fn spend_bounding_leap(pos: &mut Position, e: &Entry) {
    if ignoring(e) {
        reroll::mark_skill_used(pos, pos.acting.slot, SkillId::BoundingLeap);
    }
}

/// `free_modifiers_optional` (computed at the first leap, then kept): failing would skip a
/// stalling roll. `None`: not decided here.
fn free_optional(pos: &Position, e: &mut Entry) -> Option<bool> {
    match (e.p[RR] >> FMO_SHIFT) & 3 {
        1 => return Some(false),
        2 => return Some(true),
        _ => {}
    }
    let v = stalling_roll_at_end_of_turn(pos, pos.acting.slot)?;
    e.p[RR] = (e.p[RR] & !(3 << FMO_SHIFT)) | ((1 + v as i16) << FMO_SHIFT);
    Some(v)
}

/// The skill words of the payload (skill + 1, 0 = none).
fn skill_word(s: Option<SkillId>) -> i16 {
    s.map_or(0, |s| s as i16 + 1)
}

fn word_skill(w: i16) -> Option<SkillId> {
    (w > 0).then(|| SkillId::from_u8((w - 1) as u8))
}

fn pending(e: &Entry) -> Option<SkillId> {
    word_skill((e.p[ROLL] >> PENDING_SHIFT) & 0xff)
}

fn set_pending(e: &mut Entry, s: Option<SkillId>) {
    e.p[ROLL] = (e.p[ROLL] & !PENDING_MASK) | (skill_word(s) << PENDING_SHIFT);
}

/// The jumper's free modifier skills (`is_free_skill`: of REGULAR usage, and a candidate of
/// `is_candidate` while they are optional): his skill that ignores tackle zones when jumping
/// (Pogo), Very Long Legs, Leap; `[None; 3]` slots for what he lacks. `None`: not decided here
/// (several skills with the Pogo property).
fn free_skills(pos: &Position) -> Option<[Option<SkillId>; 3]> {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let pogo = reroll::only_skill_with(pos, slot, prop::IGNORE_TACKLEZONES_WHEN_JUMPING)?;
    let mut out = [pogo, None, None];
    if p.has_skill(SkillId::VeryLongLegs) {
        out[1] = Some(SkillId::VeryLongLegs);
    }
    if p.has_skill(SkillId::Leap) {
        out[2] = Some(SkillId::Leap);
    }
    // Only skills of REGULAR usage are free (a tracked one would be a modifier option).
    if out.iter().flatten().any(|s| reroll::tracked(*s)) {
        return None;
    }
    Some(out)
}

/// The jump minimum of the acting player from the move start to his square, without a declared
/// Diving Tackle. With the free modifiers optional (`fo`), the free skills apply only when in
/// `selected` (a bit a slot of [`free_skills`]); else all of them apply.
fn minimum_with(pos: &Position, from: Coord, to: Coord, fo: bool, free: &[Option<SkillId>; 3], selected: u8, dt: bool) -> i32 {
    let p = &pos.players[pos.acting.slot as usize];
    let on = |i: usize| free[i].is_some() && (!fo || selected & (1 << i) != 0);
    // (m37 r9) Diving Tackle's +2 (`JumpMod::diving_tackle`), accumulated before the declared
    // modifiers (`find_declared`'s prior value and count) and added after them.
    let (prior, prior_count) = if dt { (DT_VALUE, 1) } else { (0, 0) };
    let sum = prior + if fo && p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER) {
        // `prevents_free_skill_effect(skill_to_cancel_property(makesJumpingHarder))`: with the
        // free modifiers optional the skill that cancels Prehensile Tail (bb2025: Pogo, one
        // skill, checked at the leap) cancels it only when selected, which only a free skill
        // can be.
        let cancel = reroll::only_skill_with(pos, pos.acting.slot, prop::CANCELS_MAKES_JUMPING_HARDER).flatten();
        let cancelled = cancel.is_some() && (0..3).any(|i| free[i] == cancel && selected & (1 << i) != 0);
        optional_sum(pos, from, to, on(0), on(1), on(2), cancelled, prior, prior_count)
    } else {
        jump_modifier_sum(pos, from, to, on(0), on(1), false, on(2), prior, prior_count)
    };
    (p.stats[stat::AG] as i16 + sum).max(2) as i32
}

/// Diving Tackle's jump modifier (`JumpModifier("Diving Tackle", 2)`).
const DT_VALUE: i16 = 2;

/// The modifiers of the jump roll report (`find_declared`, then the accepted Diving Tackle), as
/// [`crate::report::jump_mod`] bits: the tackle zones (`max(from, to)`, unless `pogo`), the
/// Prehensile Tails next to `from` (unless `cancelled`), Very Long Legs (`vll`), Leap (`leap`,
/// by the sum and the count with Diving Tackle's before them), Diving Tackle (`dt`).
#[allow(clippy::too_many_arguments)]
fn jump_mod_bits(pos: &Position, from: Coord, to: Coord, pogo: bool, vll: bool, leap: bool, cancelled: bool, dt: bool) -> u64 {
    use crate::report::jump_mod as m;
    let opp_home = !crate::board::is_home_slot(pos.acting.slot);
    let (mut bits, mut sum, mut count) = (0u64, 0i16, dt as i16);
    if !pogo {
        let n = adjacent_with_tacklezones(pos, opp_home, from).max(adjacent_with_tacklezones(pos, opp_home, to)) as i16;
        if n > 0 {
            bits |= (n.min(15) as u64) << m::TZ_SHIFT;
            sum += n;
            count += 1;
        }
    }
    if !cancelled {
        let t = crate::moves::adjacent_with_tacklezones_and(pos, opp_home, from, prop::MAKES_JUMPING_HARDER, true);
        if t > 0 {
            bits |= (t.min(15) as u64) << m::PT_SHIFT;
            sum += 1;
            count += 1;
        }
    }
    if vll {
        bits |= m::VERY_LONG_LEGS;
        sum -= 1;
        count += 1;
    }
    let acc = if dt { DT_VALUE } else { 0 } + sum;
    if leap && (acc > 1 || (acc > 0 && count > 1)) {
        bits |= m::LEAP;
    }
    if dt {
        bits |= m::DIVING_TACKLE;
    }
    bits
}

/// `find_declared`'s sum (`moves::jump_modifier_sum`, no Consummate Professional, nothing
/// before it) with Prehensile Tail cancelled only when `cancelled`: the tackle zones
/// (`max(from, to)`, unless `pogo`), Prehensile Tail (+1 for any number of opposing players
/// with it and tackle zones next to `from`), Very Long Legs (-1, `vll`), Leap (-1, `leap`) by
/// the sum and the count.
#[allow(clippy::too_many_arguments)]
fn optional_sum(pos: &Position, from: Coord, to: Coord, pogo: bool, vll: bool, leap: bool, cancelled: bool, prior: i16, prior_count: i16) -> i16 {
    let slot = pos.acting.slot;
    let opp_home = !crate::board::is_home_slot(slot);
    let mut sum = 0i16;
    let mut count = prior_count;
    if !pogo {
        let n = adjacent_with_tacklezones(pos, opp_home, from).max(adjacent_with_tacklezones(pos, opp_home, to)) as i16;
        if n > 0 {
            sum += n;
            count += 1;
        }
    }
    if !cancelled && tail_next_to(pos, opp_home, from) {
        sum += 1;
        count += 1;
    }
    if vll {
        sum -= 1;
        count += 1;
    }
    let acc = prior + sum;
    if leap && (acc > 1 || (acc > 0 && count > 1)) {
        sum -= 1;
    }
    sum
}

/// A player of the home (or away) team with tackle zones and `makesJumpingHarder` (Prehensile
/// Tail) next to `coord`.
fn tail_next_to(pos: &Position, home_team: bool, coord: Coord) -> bool {
    coord.neighbours().iter().any(|&c| {
        c.is_on_pitch() && {
            let s = pos.board.player_at(c);
            s != NO_SLOT
                && crate::board::is_home_slot(s) == home_team
                && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
                && pos.players[s as usize].has_prop(prop::MAKES_JUMPING_HARDER)
        }
    })
}

/// The jump minimum with every free skill applying (the free modifiers not optional); `dt`:
/// with Diving Tackle's modifier.
fn minimum_roll(pos: &Position, from: Coord, to: Coord, dt: bool) -> i32 {
    let p = &pos.players[pos.acting.slot as usize];
    let (prior, prior_count) = if dt { (DT_VALUE, 1) } else { (0, 0) };
    let sum = prior
        + jump_modifier_sum(
            pos,
            from,
            to,
            p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_JUMPING),
            p.has_skill(SkillId::VeryLongLegs),
            false,
            p.has_skill(SkillId::Leap),
            prior,
            prior_count,
        );
    (p.stats[stat::AG] as i16 + sum).max(2) as i32
}

/// The [`free_skills`] slots of the selected skill (`SELECTED`).
fn selected_bits(e: &Entry, free: &[Option<SkillId>; 3]) -> Option<u8> {
    match word_skill(e.p[SELECTED]) {
        None => Some(0),
        Some(s) => free.iter().position(|f| *f == Some(s)).map(|i| 1 << i),
    }
}

/// `find_free_skills(selected, no extra modifier, roll)` filtered by the declined skill: the
/// unused free skills whose addition lowers the minimum, when the roll succeeds with every one
/// of them; the first of them (`Ok(None)`: none). `Err`: not decided here (two or more, whose
/// order `Players::skill_before` does not give; never in bb2025).
#[allow(clippy::too_many_arguments)]
fn free_candidate(pos: &Position, e: &Entry, from: Coord, to: Coord, free: &[Option<SkillId>; 3], selected: u8, dt: bool) -> Result<Option<SkillId>, ()> {
    let slot = pos.acting.slot as usize;
    let roll = (e.p[ROLL] & ROLL_MASK) as i32;
    let base = minimum_with(pos, from, to, true, free, selected, dt);
    let mut available = 0u8;
    for i in 0..3 {
        let Some(s) = free[i] else { continue };
        if pos.used[slot].has(s) || pos.acting.used_skills.has(s) {
            continue;
        }
        if minimum_with(pos, from, to, true, free, selected | 1 << i, dt) < base {
            available |= 1 << i;
        }
    }
    if available == 0 || roll <= 0 || !reroll::skill_roll_successful(roll, minimum_with(pos, from, to, true, free, selected | available, dt)) {
        return Ok(None);
    }
    let declined = word_skill(e.p[DECLINED]);
    // (m37 r12) Of several, the first in the player's list (`find_free_skills` walks
    // `all_skill_ids`): `Players::skill_before`, whose order the bridge's conversion checks
    // (`convert::jump_order_held`, the origin/fast-core-legal batch). `Err`: an order it does
    // not give (a skill with the Pogo property other than Pogo; no bb2025 player has one).
    let mut found: Option<SkillId> = None;
    for i in 0..3 {
        let Some(s) = free[i] else { continue };
        if available & (1 << i) == 0 || Some(s) == declined {
            continue;
        }
        found = match found {
            None => Some(s),
            Some(f) => match pos.players.skill_before(pos.acting.slot, s, f) {
                Some(true) => Some(s),
                Some(false) => Some(f),
                None => {
                    debug_assert!(false, "Jump: two free skills in no order skill_before gives");
                    return Err(());
                }
            },
        };
    }
    Ok(found)
}

/// `leap_1121` and the end of `execute_step_1121`; `roll`: the die is rolled (else the kept roll
/// is judged again: after a free modifier skill was answered, after the Diving Tackle answer, or
/// after a re-roll asked before it was declined).
///
/// (m37 r9) An accepted Diving Tackle (the opposing coach chose a player who has
/// `canAttemptToTackleJumpingPlayer`, the game's defender) adds its +2 to the modifiers; its use
/// is reported once (`alreadyReported`) and USING_DIVING_TACKLE goes out after the leap's other
/// parameters. The declared Bounding Leap is marked used at the end of every leap.
fn leap<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, roll: bool) -> Flow {
    let dt_on = dt_accepted(&ctx.pos, e);
    let report = dt_on && !bit(e.p[ROLL], REPORTED_SHIFT);
    if report {
        e.p[ROLL] |= 1 << REPORTED_SHIFT;
        // `ReportSkillUse(defender, the Diving Tackle skill, true, STOP_OPPONENT)`.
        if D::RECORDS {
            use crate::report::{su, Rep};
            let d = ctx.pos.g.defender;
            if let Some(Some(skill)) = reroll::only_skill_with(&ctx.pos, d, prop::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER) {
                ctx.dice.report(Rep::SkillUse { slot: d, skill, used: true, use_: su::STOP_OPPONENT, null_skill: false });
            }
        }
    }
    let flow = leap_body(ctx, e, fx, roll, dt_on);
    if flow != Flow::Unported {
        spend_bounding_leap(&mut ctx.pos, e);
    }
    if report {
        fx.publish(ParamKey::UsingDivingTackle, 1);
    }
    flow
}

/// An accepted Diving Tackle: the opposing coach chose a player (the game's defender) who has
/// `canAttemptToTackleJumpingPlayer`.
fn dt_accepted(pos: &Position, e: &Entry) -> bool {
    using_dt(e) == Some(true) && {
        let d = pos.g.defender;
        (d as usize) < crate::board::SLOTS && pos.players[d as usize].has_prop(prop::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER)
    }
}

fn leap_body<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, roll: bool, dt_on: bool) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let to = pos.board.coord(slot);
    if to == Coord::NONE {
        return Flow::Unported;
    }
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    let from = if start == Coord::NONE { to } else { start };
    // (m37 r7, class a) `stalling_roll_at_end_of_turn` is total, so is `free_optional`.
    let Some(fo) = free_optional(pos, e) else {
        debug_assert!(false, "Jump: free_optional undecided");
        return Flow::Unported;
    };
    let ignore = ignoring(e);
    let mut free = [None; 3];
    let mut selected = 0;
    let minimum = if ignore {
        // No modifier at all (`succeeds_without_modifiers`); nothing is asked about the free
        // skills (`ask_for_free_modifier_skill` and the options skip a Bounding Leap).
        if e.p[SELECTED] != 0 || e.p[DECLINED] != 0 || pending(e).is_some() {
            return Flow::Unported;
        }
        (pos.players[slot as usize].stats[stat::AG] as i32).max(2)
    } else if fo {
        // (m37 r7, class a) `free_skills` is total: `only_skill_with` always answers, and Pogo,
        // Very Long Legs and Leap are of REGULAR usage
        // (`the_free_jump_skills_are_of_regular_usage`).
        free = match free_skills(pos) {
            Some(f) => f,
            None => {
                debug_assert!(false, "Jump: free_skills undecided");
                return Flow::Unported;
            }
        };
        // `find_declared` cancels Prehensile Tail by the skill only when selected
        // (`minimum_with`); several skills that cancel it (no bb2025 player: Pogo alone has the
        // property) are `only_skill_with`'s debug assertion (m37, class a).
        // (m37 r7, class a) The selected skill is the pending candidate (`command`), one of
        // `free_skills`, which do not change during the step (the player's skills do not).
        selected = match selected_bits(e, &free) {
            Some(s) => s,
            None => {
                debug_assert!(false, "Jump: the selected skill is not a free skill");
                return Flow::Unported;
            }
        };
        minimum_with(pos, from, to, true, &free, selected, dt_on)
    } else {
        // (A selected or declined free skill only exists while they are optional.)
        if e.p[SELECTED] != 0 || e.p[DECLINED] != 0 || pending(e).is_some() {
            return Flow::Unported;
        }
        minimum_roll(pos, from, to, dt_on)
    };
    if roll {
        e.p[ROLL] = (e.p[ROLL] & !ROLL_MASK) | ctx.dice.d6(RollKind::Other) as i16;
        // (m37 r9) Every rolled die clears `modifierChoiceOffered` (leap_1121 :963-966).
        e.p[RR] &= !(1 << MCO_SHIFT);
    }
    let pos = &mut ctx.pos;
    // (m37 r11) `leap_1121` :398-415: with the after-roll modifier-ignoring skill chosen (Swift
    // as the Breeze, `usingModifierIgnoringSkill`) the unused skill is marked used and the jump
    // succeeds as a successful roll does (`check_diving_tackle_1121` while the opposing coach has
    // not answered; it no longer trips the jumper).
    let chosen = swift(e);
    if chosen {
        if let Some(Some(skill)) = reroll::only_skill_with(pos, slot, prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL) {
            if !pos.used[slot as usize].has(skill) && !pos.acting.used_skills.has(skill) {
                reroll::mark_skill_used(pos, slot, skill);
                // `ReportSkillUse(player, skill, true, PASS_JUMP_WITHOUT_MODIFIERS)`.
                if D::RECORDS {
                    use crate::report::{su, Rep};
                    ctx.dice.report(Rep::SkillUse { slot, skill, used: true, use_: su::PASS_JUMP_WITHOUT_MODIFIERS, null_skill: false });
                }
            }
        }
    }
    // `ReportJumpRoll(player, successful, roll, minimum, re_rolled, modifiers)` for a rolled die
    // (not with the after-roll skill chosen: the engine returns before it).
    if D::RECORDS && roll && !chosen {
        let pos = &ctx.pos;
        let p = &pos.players[slot as usize];
        let mods = if ignore {
            0
        } else if fo {
            let on = |i: usize| free[i].is_some() && selected & (1 << i) != 0;
            let cancelled = p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER) && {
                let cancel = reroll::only_skill_with(pos, slot, prop::CANCELS_MAKES_JUMPING_HARDER).flatten();
                cancel.is_some() && (0..3).any(|i| free[i] == cancel && selected & (1 << i) != 0)
            };
            jump_mod_bits(pos, from, to, on(0), on(1), on(2), cancelled, dt_on)
        } else {
            let (pogo, vll, lp) = (p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_JUMPING), p.has_skill(SkillId::VeryLongLegs), p.has_skill(SkillId::Leap));
            jump_mod_bits(pos, from, to, pogo, vll, lp, p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER), dt_on)
        };
        let r = (e.p[ROLL] & ROLL_MASK) as i32;
        let re_rolled = reroll::action_of(e.p[RR], 0) == action::JUMP && reroll::source_of(e.p[RR], 0) != source::NONE;
        ctx.dice.report(crate::report::Rep::Roll {
            id: crate::report::RollId::Jump,
            slot,
            ok: reroll::skill_roll_successful(r, minimum),
            roll: r as i8,
            minimum: minimum as i8,
            re_rolled,
            mods,
        });
    }
    let pos = &mut ctx.pos;
    if chosen || reroll::skill_roll_successful((e.p[ROLL] & ROLL_MASK) as i32, minimum) {
        // `check_diving_tackle_1121` before the opposing coach answered.
        if using_dt(e).is_none() {
            if let Some(flow) = check_diving_tackle(pos, e, from, to, fo, &free, selected) {
                return flow;
            }
        }
        set_status(e, SUCCESS);
        crate::acting::set_jumping(pos, false);
        fx.publish(ParamKey::Jumped, 1);
        return Flow::Next;
    }
    // The Diving Tackle modifiers of the failure (`pending_diving_tackle`): the one an opponent
    // could still declare before the answer, the accepted one after it.
    let pending_dt = if using_dt(e).is_none() { jump_tackle_pending(pos, from, to) } else { dt_on };
    // The rescue options (`find_options_1121`) are not held: Consummate Professional, or an
    // option of the after-roll modifier-ignoring skill (Swift as the Breeze).
    let p = &pos.players[slot as usize];
    if p.has_skill(SkillId::ConsummateProfessional) {
        debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // The options are judged against the minimum with the pending Diving Tackle.
    let options_minimum = if pending_dt == dt_on || ignore {
        minimum
    } else if fo {
        minimum_with(pos, from, to, true, &free, selected, pending_dt)
    } else {
        minimum_roll(pos, from, to, pending_dt)
    };
    // (m37 r11) The option of Swift as the Breeze (`find_options_1121`).
    let Some(option) = ignore_after_roll_option(pos, e, ignore, options_minimum) else {
        return Flow::Unported;
    };
    set_status(e, FAILURE);
    if ignore {
        // The first failure: the declared Bounding Leap's re-roll is used by itself (the jump's
        // only re-roll source, unused until the end of the leap), and the jump is rolled again;
        // after it, the failure stands (no option is offered with the skill in use).
        if reroll::action_of(e.p[RR], 0) != action::JUMP {
            reroll::set_action(&mut e.p[RR], 0, action::JUMP);
            set_status(e, WAITING_FOR_RE_ROLL);
            return leap(ctx, e, fx, true);
        }
        return handle_failure(pos, e, fx);
    }
    if fo {
        // `ask_for_free_modifier_skill` (with the pending Diving Tackle among its modifiers),
        // then a declined free skill fails on purpose.
        if pending(e).is_none() {
            match free_candidate(pos, e, from, to, &free, selected, pending_dt) {
                Err(()) => return Flow::Unported,
                Ok(Some(skill)) => {
                    set_pending(e, Some(skill));
                    set_status(e, WAITING_FOR_SKILL_USE);
                    return Flow::Continue;
                }
                Ok(None) => {}
            }
        }
        if e.p[DECLINED] != 0 {
            return handle_failure(pos, e, fx);
        }
    }
    if reroll::action_of(e.p[RR], 0) != action::JUMP {
        reroll::set_action(&mut e.p[RR], 0, action::JUMP);
        // `ask_for_rescue`: `modifierChoiceOffered` becomes whether an option is offered. (m37
        // r11) With the option the re-roll modifier choice is asked whatever re-roll is left.
        if option {
            e.p[RR] |= 1 << MCO_SHIFT;
        } else {
            e.p[RR] &= !(1 << MCO_SHIFT);
        }
        if option || rescue_offered(pos) {
            set_status(e, WAITING_FOR_RE_ROLL);
            // With the option the re-roll modifier choice, else the re-roll dialog.
            if D::RECORDS {
                let slot = ctx.pos.acting.slot;
                if option {
                    crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
                } else {
                    crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
                }
            }
            return Flow::Continue;
        }
    } else if option {
        // (m37 r11) :1051-1056: the re-roll is gone, but the option can still save the jump
        // (the modifier choice without re-rolls).
        e.p[RR] |= 1 << MCO_SHIFT;
        set_status(e, WAITING_FOR_RE_ROLL);
        if D::RECORDS {
            crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
        }
        return Flow::Continue;
    }
    handle_failure(pos, e, fx)
}

/// `ask_for_rescue` with no modifier option and the re-roll possible
/// (`ask_for_reroll_if_available_request_with_messages`, the declared Bounding Leap ignored,
/// the jump's only re-roll skill): the offer of `reroll::offer_with` with no action skill.
/// (m37 r9) An offer only a single-die skill raises (Halfling Luck, Thinking Man's Troll) is the
/// bb2025 "TRR" offer with `team_re_roll_option` true: a bare accept is the team re-roll, an
/// accept naming the skill spends it (`reroll::use_source`, the command's source first).
fn rescue_offered(pos: &Position) -> bool {
    match reroll::offer_with(pos, false) {
        // (m37 r6, class a) `reroll::offer_with` decides every offer since m37: no offer.
        Offer::Unknown => {
            debug_assert!(false, "reroll::offer_with undecided");
            false
        }
        Offer::Asked => true,
        Offer::None => false,
    }
}

/// (m37 r9) `check_diving_tackle_1121` after a successful roll before the opposing coach's
/// answer: `None` when no tackler is eligible (the jump succeeds). Else, when Diving Tackle's +2
/// would trip the jumper (not with the declared Bounding Leap in use) and no re-roll or option was
/// offered for it yet: the free modifier skill question with its modifier (WAITING_FOR_SKILL_USE),
/// else (no free skill declined) the re-roll offer while the jump was not re-rolled
/// (`dtRerollAsked` and `modifierChoiceOffered` set, WAITING_FOR_RE_ROLL). Otherwise the opposing
/// coach's player choice (DIVING_TACKLE): WAITING_FOR_SKILL_USE with no skill pending.
#[allow(clippy::too_many_arguments)]
fn check_diving_tackle(pos: &Position, e: &mut Entry, from: Coord, to: Coord, fo: bool, free: &[Option<SkillId>; 3], selected: u8) -> Option<Flow> {
    if !jump_tackle_pending(pos, from, to) {
        return None;
    }
    let ignore = ignoring(e);
    let minimum = if ignore {
        0
    } else if fo {
        minimum_with(pos, from, to, true, free, selected, true)
    } else {
        minimum_roll(pos, from, to, true)
    };
    // :606-607: a skill ignoring the modifiers (also the one chosen after the roll) ignores
    // Diving Tackle's too.
    let trips = !ignore && !swift(e) && !reroll::skill_roll_successful((e.p[ROLL] & ROLL_MASK) as i32, minimum);
    if trips && !bit(e.p[ROLL], DT_ASKED_SHIFT) && !bit(e.p[RR], MCO_SHIFT) {
        if fo && pending(e).is_none() {
            match free_candidate(pos, e, from, to, free, selected, true) {
                Err(()) => return Some(Flow::Unported),
                Ok(Some(skill)) => {
                    set_pending(e, Some(skill));
                    set_status(e, WAITING_FOR_SKILL_USE);
                    return Some(Flow::Continue);
                }
                Ok(None) => {}
            }
        }
        if e.p[DECLINED] == 0 {
            // The options (`find_options_1121` with Diving Tackle's modifier; m37 r11: the
            // option of Swift as the Breeze), asked whatever re-roll is left.
            let Some(option) = ignore_after_roll_option(pos, e, ignore, minimum) else {
                return Some(Flow::Unported);
            };
            if option || (reroll::action_of(e.p[RR], 0) != action::JUMP && rescue_offered(pos)) {
                e.p[ROLL] |= 1 << DT_ASKED_SHIFT;
                e.p[RR] |= 1 << MCO_SHIFT;
                set_status(e, WAITING_FOR_RE_ROLL);
                return Some(Flow::Continue);
            }
        }
    }
    set_status(e, WAITING_FOR_SKILL_USE);
    Some(Flow::Continue)
}

/// Whether `find_options_1121` holds an option of the after-roll modifier-ignoring skill (Swift
/// as the Breeze, `canChooseToIgnoreJumpModifierAfterRoll`) for the failed kept roll, the player
/// without Consummate Professional (the only other non-free candidate): none with the declared
/// Bounding Leap in use or a declined free skill (no options then); else the skill, unused in his
/// own set and the activation's, lowers the minimum (to `max(2, AG)`, `minimum_roll` with it)
/// below `minimum`, and the roll succeeds against that; none once offered
/// (`modifierChoiceOffered`). `None`: not decided here (never since m37 r11: `only_skill_with`
/// always answers and Swift as the Breeze is a tracked skill; debug-asserted).
fn ignore_after_roll_option(pos: &Position, e: &Entry, ignore: bool, minimum: i32) -> Option<bool> {
    let Some(skill) = swift_skill(pos)? else { return Some(false) };
    if bit(e.p[RR], MCO_SHIFT) {
        return Some(false);
    }
    Some(swift_saves(pos, e, ignore, minimum, skill))
}

/// The acting player's after-roll modifier-ignoring skill (`canChooseToIgnoreJumpModifierAfterRoll`:
/// Swift as the Breeze), `Some(None)` without one. `None`: not decided (several such skills, or one
/// of REGULAR usage, which would be a free skill): no bb2025 player (class a, debug-asserted).
fn swift_skill(pos: &Position) -> Option<Option<SkillId>> {
    let Some(only) = reroll::only_skill_with(pos, pos.acting.slot, prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL) else {
        debug_assert!(false, "Jump: several after-roll modifier-ignoring skills");
        return None;
    };
    match only {
        Some(s) if !reroll::tracked(s) => {
            debug_assert!(false, "Jump: an after-roll modifier-ignoring skill of REGULAR usage");
            None
        }
        o => Some(o),
    }
}

/// The option of `skill` (Swift as the Breeze) against `minimum`, `modifierChoiceOffered` aside:
/// not with the declared Bounding Leap in use or a declined free skill, the skill unused in his
/// own set and the activation's, the minimum without modifiers (`max(2, AG)`) below `minimum` and
/// the kept roll successful against it.
fn swift_saves(pos: &Position, e: &Entry, ignore: bool, minimum: i32, skill: SkillId) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || ignore || e.p[DECLINED] != 0 || pos.used[slot as usize].has(skill) || pos.acting.used_skills.has(skill) {
        return false;
    }
    let without = (pos.players[slot as usize].stats[stat::AG] as i32).max(2);
    without < minimum && reroll::skill_roll_successful((e.p[ROLL] & ROLL_MASK) as i32, without)
}

/// (m37 r11) The modifier option the open re-roll dialog offers (`modifierOptions` of the
/// DialogReRollModifierChoiceParameter, the one-skill option of Swift as the Breeze), `None`
/// when the step does not wait at that dialog with it. Recomputed from the position: the step
/// waits for the re-roll answer with `modifierChoiceOffered` set and the skill not chosen yet,
/// and the option holds against the minimum with the Diving Tackle modifier that was pending or
/// accepted when it was asked (nothing it reads changes while the step waits). Read by the legal
/// list and by [`command`].
pub fn modifier_option(pos: &Position, e: &Entry) -> Option<SkillId> {
    if status(e) != WAITING_FOR_RE_ROLL || !bit(e.p[RR], MCO_SHIFT) || swift(e) || pos.acting.slot == NO_SLOT {
        return None;
    }
    let skill = swift_skill(pos)??;
    let (from, to) = jump_squares(pos, e);
    let dt = match using_dt(e) {
        None => jump_tackle_pending(pos, from, to),
        Some(_) => dt_accepted(pos, e),
    };
    let minimum = if (e.p[RR] >> FMO_SHIFT) & 3 == 2 {
        let free = free_skills(pos)?;
        let selected = selected_bits(e, &free)?;
        minimum_with(pos, from, to, true, &free, selected, dt)
    } else {
        minimum_roll(pos, from, to, dt)
    };
    swift_saves(pos, e, ignoring(e), minimum, skill).then_some(skill)
}

/// `handle_failure`.
fn handle_failure(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    crate::acting::set_jumping(pos, false);
    let tackler = if (pos.g.defender as usize) < crate::board::SLOTS { pos.g.defender } else { NO_SLOT };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Type(fall::drop_jump(tackler)).pack());
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    let from = if e.p[ROLL] & ROLL_MASK > 1 {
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
        // (m37) `update_move_squares` refuses nothing.
        let _ = update_move_squares(pos, false);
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
    // pre-roll skill question, which is not held): nothing changes.
    if !matches!(
        a.kind,
        act::USE_RE_ROLL | act::DECLINE_RE_ROLL | act::USE_SKILL | act::SELECT_PLAYER | act::SELECT_NONE | act::RE_ROLL_MODIFIER_CHOICE
    ) {
        return Flow::Continue;
    }
    // (m37 r11) CLIENT_RE_ROLL_MODIFIER_CHOICE (:785-791, `commit_modifier_choice` :804-843):
    // the option of Swift as the Breeze the open dialog offers ([`modifier_option`]; any other
    // choice is refused at the decision, the engine waits on with nothing changed). It sets
    // `usingModifierIgnoringSkill` and `modifierChoiceOffered`, and the step runs again without
    // using a re-roll or rolling (`modifier_choice_applied`): the jump succeeds.
    if a.kind == act::RE_ROLL_MODIFIER_CHOICE {
        match modifier_option(&ctx.pos, e) {
            Some(s) if a.a == s as i16 && a.b == 0 => {}
            _ => return Flow::Unported,
        }
        set_swift(e);
        e.p[RR] |= 1 << MCO_SHIFT;
        let pos = &ctx.pos;
        if !pos.acting.flag(ap::JUMPING) || !can_still_jump(pos) {
            return Flow::Next;
        }
        return leap(ctx, e, fx, false);
    }
    // CLIENT_USE_SKILL: only the pending free modifier skill (`commit_free_modifier_skill`: into
    // the selected or the declined skills); the kept roll is judged again without the re-roll
    // (`modifier_choice_applied`). Any other skill waits on.
    if a.kind == act::USE_SKILL {
        let Some(skill) = pending(e) else { return Flow::Continue };
        if a.b != skill as i16 {
            return Flow::Continue;
        }
        let at = if a.a != 0 { SELECTED } else { DECLINED };
        // The engine's lists hold more; the payload one skill each.
        if e.p[at] != 0 && e.p[at] != skill_word(Some(skill)) {
            return Flow::Unported;
        }
        e.p[at] = skill_word(Some(skill));
        set_pending(e, None);
        // `commit_free_modifier_skill`: `ReportSkillUse(acting, skill, used, ADD_AGILITY_MODIFIER)`.
        if D::RECORDS {
            use crate::report::{su, Rep};
            let slot = ctx.pos.acting.slot;
            ctx.dice.report(Rep::SkillUse { slot, skill, used: a.a != 0, use_: su::ADD_AGILITY_MODIFIER, null_skill: false });
        }
        let pos = &ctx.pos;
        if !pos.acting.flag(ap::JUMPING) || !can_still_jump(pos) {
            return Flow::Next;
        }
        return leap(ctx, e, fx, false);
    }
    // (m37 r9) The opposing coach's Diving Tackle player choice (CLIENT_PLAYER_CHOICE of mode
    // DIVING_TACKLE, or CLIENT_SELECT_PLAYER while waiting for it): the chosen player becomes the
    // game's defender (nobody for none), `usingDivingTackle` says whether one was chosen, and the
    // step runs again. Outside that wait the fast core refuses the choice at the decision (no
    // dialog asks for it there).
    if matches!(a.kind, act::SELECT_PLAYER | act::SELECT_NONE) {
        if !waiting_for_diving_tackle(e) {
            return Flow::Unported;
        }
        let chosen = if a.kind == act::SELECT_PLAYER && a.a >= 0 && (a.a as usize) < crate::board::SLOTS {
            a.a as crate::board::Slot
        } else if a.kind == act::SELECT_NONE {
            NO_SLOT
        } else {
            return Flow::Unported;
        };
        set_using_dt(e, chosen != NO_SLOT);
        ctx.pos.g.defender = chosen;
        return start(ctx, e, fx);
    }
    if reroll::action_of(e.p[RR], 0) != action::JUMP {
        // (m37 r9) The re-roll asked before the Diving Tackle answer (`dtRerollAsked`): the
        // answer makes JUMP the re-rolled action (`set_re_rolled_jump`). Any other re-roll answer
        // while no jump re-roll is under way is refused at the decision.
        if !(bit(e.p[ROLL], DT_ASKED_SHIFT) && status(e) == WAITING_FOR_RE_ROLL) {
            return Flow::Unported;
        }
        reroll::set_action(&mut e.p[RR], 0, action::JUMP);
    }
    match a.kind {
        // A bare accept is the offered team re-roll. (m37 r10) An accept that names its source:
        // the use spends the name (`reroll::use_*`, the command's source first), and the step
        // records the name ([`recorded_source`]), which it holds if it waits again; a name the
        // list does not hold is unported only then.
        act::USE_RE_ROLL => {
            reroll::set_source(&mut e.p[RR], 0, source::TEAM);
            let recorded = recorded_source(ctx.pos.g.named_re_roll);
            // (12-29, class d) A name the payload cannot record is refused here, before the
            // re-roll's die, when the step could wait again after it (the wide debug self-play,
            // dwarf v human seed 970687 and old_world_alliance_ogre mirror seed 995121: a skill
            // name, then the Diving Tackle or free-skill wait after the die).
            if recorded.is_none() && wait_possible_after_roll(&ctx.pos, e) {
                return Flow::Unported;
            }
            let flow = start(ctx, e, fx);
            if flow == Flow::Continue && reroll::action_of(e.p[RR], 0) == action::JUMP {
                match recorded {
                    Some(s) => reroll::set_source(&mut e.p[RR], 0, s),
                    None => {
                        debug_assert!(false, "Jump: an unrecorded source waits again (wait_possible_after_roll said no)");
                        return Flow::Unported;
                    }
                }
            }
            return flow;
        }
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        _ => return Flow::Continue,
    }
    start(ctx, e, fx)
}

/// (12-29) Whether the step can wait again after a re-rolled jump die (an over-approximation,
/// read before the re-roll): a jump tackler is eligible (the Diving Tackle choice or its
/// re-roll offer), an unused free modifier skill can be asked, or the after-roll
/// modifier-ignoring skill (Swift as the Breeze) can be offered.
fn wait_possible_after_roll(pos: &Position, e: &Entry) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return false;
    }
    let to = pos.board.coord(slot);
    let start = crate::steps::word_sq(e.p[MOVE_START]);
    let from = if start == Coord::NONE { to } else { start };
    if jump_tackle_pending(pos, from, to) {
        return true;
    }
    // (On a copy: `free_optional` caches its answer in the entry.)
    let mut copy = *e;
    if free_optional(pos, &mut copy) != Some(false) {
        if let Some(free) = free_skills(pos) {
            if free.iter().flatten().any(|&s| !pos.used[slot as usize].has(s) && !pos.acting.used_skills.has(s)) {
                return true;
            }
        }
    }
    !matches!(swift_skill(pos), Some(None))
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::MoveStart => e.p[MOVE_START] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        // `Some(v)` (m37 r9: held, [`DT_SHIFT`]). The Jump's own publication reaches it while it
        // waits after an accepted Diving Tackle (the re-roll offer of the failed leap).
        ParamKey::UsingDivingTackle => set_using_dt(e, p.v != 0),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (m37 r7) The proof of `free_skills` being total: the skill with Pogo's property (Pogo),
    /// Very Long Legs and Leap are of REGULAR usage, never tracked.
    #[test]
    fn the_free_jump_skills_are_of_regular_usage() {
        for s in [SkillId::Pogo, SkillId::VeryLongLegs, SkillId::Leap] {
            assert!(!reroll::tracked(s), "{s:?}");
        }
    }
    use crate::enums::{PlayerAction, StepId, TurnMode};
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    #[derive(Clone)]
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

    /// step_jump.rs `leap_1121` with Swift as the Breeze (`find_options_1121`): a failed roll
    /// that would not succeed against `max(2, AG)` either (a 1, or a 2 for AG3) has no option, so
    /// the skill changes nothing (the plain re-roll offer, else the fall); a roll it would save
    /// (a 3 with a tackle zone, 4+) is the modifier choice (m37 r11, the next test); a used skill
    /// offers nothing.
    #[test]
    fn swift_as_the_breeze_without_an_option_changes_nothing() {
        assert!(breeze(&[], 0, false).pos.players[J as usize].has_prop(prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL));
        let mut c = breeze(&[1], 0, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
        let mut c = breeze(&[2], 1, false);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(modifier_option(&c.pos, &e), None);
        assert!(!bit(e.p[RR], MCO_SHIFT));
        let mut c = breeze(&[3], 0, true);
        c.pos.used[J as usize].insert(SkillId::SwiftAsTheBreeze);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
    }

    /// The jumper of [`jumper`] with Swift as the Breeze; `tz`: an opponent next to the landing
    /// square (the leap 4+).
    fn breeze(dice: &'static [i32], rerolls: i8, tz: bool) -> Box<Ctx<Fixed>> {
        let mut c = jumper(dice, rerolls);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::SwiftAsTheBreeze);
        c.pos.players[J as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        if tz {
            c.pos.board.set_coord(OPP, Coord::new(8, 6));
            c.pos.board.set_state(OPP, PState(STANDING));
        }
        c
    }

    fn swift_used(c: &Ctx<Fixed>) -> bool {
        c.pos.used[J as usize].has(SkillId::SwiftAsTheBreeze) || c.pos.acting.used_skills.has(SkillId::SwiftAsTheBreeze)
    }

    /// (m37 r11) step_jump.rs `swift_as_the_breeze_is_a_modifier_option` (1121 leap :398-415,
    /// askForRescue :524-538, commitModifierChoice :206-236): a 3 fails the 4+ leap and passes
    /// `max(2, AG)`, so the modifier choice is asked with no re-roll left (`modifierChoiceOffered`);
    /// choosing the skill sets `usingModifierIgnoringSkill`, rolls nothing, spends the skill and
    /// the leap succeeds. Another skill is refused at the decision; the decline falls.
    #[test]
    fn swift_as_the_breeze_is_a_modifier_option() {
        let mut c = breeze(&[3], 0, true);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(status(&e), WAITING_FOR_RE_ROLL);
        assert!(bit(e.p[RR], MCO_SHIFT) && !swift(&e));
        assert_eq!(modifier_option(&c.pos, &e), Some(SkillId::SwiftAsTheBreeze));
        let other = Action::new(act::RE_ROLL_MODIFIER_CHOICE, SkillId::Leap as i16, 0);
        assert_eq!(command(&mut c, &mut e.clone(), &other, &mut fx), Flow::Unported);
        let mut d = e;
        assert_eq!(command(&mut c, &mut d, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert!(!swift_used(&c));
        let mut c = breeze(&[3], 0, true);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let choice = Action::new(act::RE_ROLL_MODIFIER_CHOICE, SkillId::SwiftAsTheBreeze as i16, 0);
        assert_eq!(command(&mut c, &mut e, &choice, &mut fx), Flow::Next);
        assert!(swift(&e) && swift_used(&c) && !c.pos.acting.flag(ap::JUMPING));
        assert_eq!(c.dice.main_calls(), 1);
        assert_eq!(published(&fx), vec![(ParamKey::Jumped, 1)]);
        assert_eq!(modifier_option(&c.pos, &e), None);
    }

    /// (12-30, accepted_codes) The list at the modifier choice: CLIENT_RE_ROLL_MODIFIER_CHOICE
    /// naming Swift as the Breeze (DialogReRollPropertiesHandler's option button) is listed with
    /// the decline, direct and oracle alike, and its trial is accepted. No roster in `data/`
    /// holds the skill (only `skills/mixed_skills.json`), so no coverage set reaches it: this
    /// test is its coverage (docs/fast/ACCEPTED_CODES.md).
    #[test]
    fn the_modifier_choice_is_listed() {
        std::thread::Builder::new().stack_size(64 << 20).spawn(modifier_choice_case).unwrap().join().unwrap();
    }

    fn modifier_choice_case() {
        use crate::legal::{decode, legal, trial, LegalBuf, Scratch, Status, Trial};
        let mut c = breeze(&[3], 0, true);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let m = crate::machine::Machine::at_decision(crate::stack::Stack::new(), e);
        let choice = Action::new(act::RE_ROLL_MODIFIER_CHOICE, SkillId::SwiftAsTheBreeze as i16, 0);
        let mut lists = Vec::new();
        for oracle in [false, true] {
            let (mut buf, mut s) = (Box::new(LegalBuf::new()), Box::new(Scratch::new()));
            s.oracle = oracle;
            assert_eq!(legal(&m, &*c, &mut buf, &mut s), Status::Listed);
            let mut list: Vec<Action> = buf.as_slice().iter().map(|&x| decode(x, &buf)).collect();
            assert!(list.contains(&choice), "oracle {oracle}: {list:?}");
            assert!(list.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)), "{list:?}");
            assert!(!list.iter().any(|a| a.kind == act::RE_ROLL_MODIFIER_CHOICE && a.a != SkillId::SwiftAsTheBreeze as i16), "{list:?}");
            assert_eq!(trial(&m, &*c, choice, &mut s), Trial::Accepted);
            list.sort_by_key(|a| (a.kind, a.a, a.b));
            lists.push(list);
        }
        assert_eq!(lists[0], lists[1]);
    }

    /// (m37 r11) 1121 leap :1051-1056: after a used re-roll fails again the option is still asked
    /// (the modifier choice without re-rolls); 1121 checkDivingTackle :606-628: a leap Diving
    /// Tackle's +2 would trip is asked the option too, and once chosen the opposing coach's
    /// accepted tackle no longer trips the jumper.
    #[test]
    fn swift_as_the_breeze_after_a_re_roll_and_against_diving_tackle() {
        let mut c = breeze(&[3, 3], 1, true);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(modifier_option(&c.pos, &e), Some(SkillId::SwiftAsTheBreeze));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(modifier_option(&c.pos, &e), Some(SkillId::SwiftAsTheBreeze));
        let choice = Action::new(act::RE_ROLL_MODIFIER_CHOICE, SkillId::SwiftAsTheBreeze as i16, 0);
        assert_eq!(command(&mut c, &mut e, &choice, &mut fx), Flow::Next);
        // Diving Tackle: a 4 passes the 4+ leap, not the 5+ with the +2; no re-roll.
        let mut c = tackled(&[4], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::SwiftAsTheBreeze);
        c.pos.players[J as usize].set_skills(skills);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(bit(e.p[ROLL], DT_ASKED_SHIFT) && status(&e) == WAITING_FOR_RE_ROLL);
        assert_eq!(modifier_option(&c.pos, &e), Some(SkillId::SwiftAsTheBreeze));
        assert_eq!(command(&mut c, &mut e, &choice, &mut fx), Flow::Continue);
        assert!(waiting_for_diving_tackle(&e) && swift_used(&c));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
        assert_eq!(published(&fx), vec![(ParamKey::Jumped, 1), (ParamKey::UsingDivingTackle, 1)]);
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

    /// The jumper of [`jumper`] with an away Diving Tackler next to the move start (4, 5): one
    /// tackle zone there makes the leap 4+, with Diving Tackle's +2 (Leap then -1) 5+.
    fn tackled(dice: &'static [i32], rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = jumper(dice, rerolls);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::DivingTackle);
        c.pos.players[OPP as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        c.pos.board.set_coord(OPP, Coord::new(4, 5));
        c.pos.board.set_state(OPP, PState(STANDING));
        c
    }

    /// (m37 r9) step_jump.rs `diving_tackle_is_always_asked` (1121 checkDivingTackle :639-644): a
    /// successful leap away from an eligible tackler asks the opposing coach even when Diving
    /// Tackle cannot trip the jumper; choosing the tackler makes him the defender, publishes
    /// USING_DIVING_TACKLE (once, after JUMPED) and the leap stands. Choosing nobody: the leap
    /// stands, nothing about Diving Tackle goes out.
    #[test]
    fn diving_tackle_is_always_asked() {
        for chosen in [Some(OPP), None] {
            let mut c = tackled(&[6], 0);
            let mut e = entry();
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert!(waiting_for_diving_tackle(&e) && published(&fx).is_empty());
            let (from, to) = jump_squares(&c.pos, &e);
            assert_eq!(eligible_jump_tacklers(&c.pos, from, to), 1 << OPP);
            let a = match chosen {
                Some(s) => Action::new(act::SELECT_PLAYER, s as i16, 0),
                None => Action::new(act::SELECT_NONE, 0, 0),
            };
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert_eq!(c.dice.main_calls(), 1);
            assert_eq!(c.pos.g.defender, chosen.unwrap_or(NO_SLOT));
            let mut want = vec![(ParamKey::Jumped, 1)];
            if chosen.is_some() {
                want.push((ParamKey::UsingDivingTackle, 1));
            }
            assert_eq!(published(&fx), want);
            assert!(!c.pos.acting.flag(ap::JUMPING));
        }
        // A jumper who cancels the tackle of a jumping player is not asked.
        let mut c = tackled(&[6], 0);
        let cancel = prop::CANCELS_CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER.0;
        let mut props = PropSet::EMPTY;
        props.0[(cancel >> 6) as usize] |= 1 << (cancel & 63);
        c.pos.players[J as usize] = PlayerData::new([6, 3, 3, 4, 8], *c.pos.players[J as usize].skills(), props);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Next);
    }

    /// (m37 r9) step_jump.rs `diving_tackle_can_stop_a_leap`: a 4 passes the 4+ leap but not the
    /// 5+ with Diving Tackle; with no re-roll the opposing coach is asked at once, and accepting
    /// re-reads the same roll with the +2: the leap fails (the tackler the DropJump's).
    #[test]
    fn diving_tackle_can_stop_a_leap() {
        let mut c = tackled(&[4], 0);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(waiting_for_diving_tackle(&e));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 1);
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::SteadyFootingContext, Sfc::Type(fall::drop_jump(OPP)).pack()),
                (ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32),
                (ParamKey::Jumped, 1),
                (ParamKey::UsingDivingTackle, 1),
            ]
        );
        // A choice outside the wait is refused at the decision.
        let mut c = tackled(&[], 0);
        assert_eq!(command(&mut c, &mut entry(), &Action::new(act::SELECT_NONE, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// (m37 r9) util_server_re_roll.rs `re_roll_offer`: a jumper with no team re-roll and an
    /// unused single-die skill (Halfling Luck) is offered the bb2025 "TRR" dialog with the skill
    /// (`team_re_roll_option` true); an accept naming the skill spends it and rolls again.
    #[test]
    fn a_single_die_skill_raises_the_jump_re_roll_offer() {
        let mut c = jumper(&[2, 4], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::HalflingLuck);
        c.pos.players[J as usize].set_skills(skills);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(status(&e), WAITING_FOR_RE_ROLL);
        c.pos.g.named_re_roll = reroll::named::skill(SkillId::HalflingLuck);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
        assert!(c.pos.used[J as usize].has(SkillId::HalflingLuck) || c.pos.acting.used_skills.has(SkillId::HalflingLuck));
    }

    /// (m37 r9) 1121 checkDivingTackle :611-628: a leap Diving Tackle would trip is offered the
    /// re-roll first (`dtRerollAsked`, `modifierChoiceOffered`). A decline judges the kept roll
    /// again and asks the opposing coach; an accept rolls again without spending the team re-roll
    /// (the engine uses none on this path) and asks him after a success.
    #[test]
    fn the_re_roll_is_offered_before_a_tripping_diving_tackle() {
        let mut c = tackled(&[4], 1);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(status(&e), WAITING_FOR_RE_ROLL);
        assert!(bit(e.p[ROLL], DT_ASKED_SHIFT) && bit(e.p[RR], MCO_SHIFT) && !waiting_for_diving_tackle(&e));
        let mut d = e;
        assert_eq!(command(&mut c, &mut d, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert!(waiting_for_diving_tackle(&d));
        assert_eq!(c.dice.main_calls(), 1);
        let mut c = tackled(&[4, 6], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert!(waiting_for_diving_tackle(&e));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, e.p[ROLL] & ROLL_MASK), (2, 1, 6));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut fx), Flow::Next);
    }

    /// (m37 r10) step_jump.rs `handle_command_1121` (`setReRollSource(command source)`): an
    /// accept naming "Drive Bonus ReRoll" spends the drive bonus re-roll, the leap succeeds and
    /// the Diving Tackle question makes the step wait again holding the name (m37s_r9_jump,
    /// heuristic 78577); the answer then uses no re-roll. A name the list does not hold (a
    /// skill's) is unported only when the step waits again.
    #[test]
    fn a_named_source_is_held_while_the_jump_waits_again() {
        let mut c = tackled(&[2, 6], 1);
        c.pos.turn[0].rerolls_brilliant_coaching_one_drive = 1;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(status(&e), WAITING_FOR_RE_ROLL);
        c.pos.g.named_re_roll = reroll::named::DRIVE_BONUS;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        c.pos.g.named_re_roll = reroll::named::NONE;
        assert!(waiting_for_diving_tackle(&e));
        assert_eq!(reroll::source_of(e.p[RR], 0), 2);
        assert_eq!(SOURCE_NAMES[1], "Drive Bonus ReRoll");
        assert_eq!((c.pos.turn[0].rerolls_brilliant_coaching_one_drive, c.dice.main_calls()), (0, 2));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
        // The names: the bare accept is "TRR"; a skill's name is not held.
        assert_eq!(recorded_source(reroll::named::NONE), Some(source::TEAM));
        assert_eq!(recorded_source(reroll::named::TEAM_MASCOT), Some(3));
        assert_eq!(recorded_source(reroll::named::skill(SkillId::HalflingLuck)), None);
        let mut c = tackled(&[2, 6], 1);
        c.pos.players[J as usize].set_skills({
            let mut s = SkillSet::EMPTY;
            s.insert(SkillId::Leap);
            s.insert(SkillId::HalflingLuck);
            s
        });
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        c.pos.g.named_re_roll = reroll::named::skill(SkillId::HalflingLuck);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
    }

    /// `make_game_with_bounding_leaper`: the jumper with Leap and Bounding Leap, one opposing
    /// tackle zone on the landing square (a 3 fails with the modifiers, 4+), `declared`: the
    /// jump is declared with the skill (`jumpsWithoutModifiers`).
    fn bounding_leaper(dice: &'static [i32], rerolls: i8, declared: bool) -> Box<Ctx<Fixed>> {
        let mut c = jumper(dice, rerolls);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::BoundingLeap);
        c.pos.players[J as usize].set_skills(skills);
        c.pos.board.set_coord(OPP, Coord::new(8, 6));
        c.pos.board.set_state(OPP, PState(STANDING));
        if declared {
            c.pos.acting.set_flag(ap::JUMPS_WITHOUT_MODIFIERS, true);
        }
        c
    }

    fn bounding_leap_used(c: &Ctx<Fixed>) -> bool {
        c.pos.used[J as usize].has(SkillId::BoundingLeap) || c.pos.acting.used_skills.has(SkillId::BoundingLeap)
    }

    /// `bounding_leap_ignores_modifiers_and_is_spent`: declared, a 3 passes against the bare
    /// agility; the skill is spent and `jumping` (with `jumpsWithoutModifiers`) cleared.
    /// `bounding_leap_failure_rerolls_without_a_dialog`: a failed roll is rolled again at once
    /// (two dice, no offer, the team re-roll untouched), the skill spent either way.
    /// `undeclared_bounding_leap_is_not_a_reroll`: undeclared, the team re-roll is offered and
    /// the skill stays unused.
    #[test]
    fn the_declared_bounding_leap_ignores_the_modifiers_and_re_rolls_itself() {
        let mut c = bounding_leaper(&[3], 0, true);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(bounding_leap_used(&c) && !c.pos.acting.flag(ap::JUMPING) && !c.pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS));
        assert_eq!((published(&fx), c.dice.main_calls()), (vec![(ParamKey::Jumped, 1)], 1));
        assert!(ignoring(&e));

        let mut c = bounding_leaper(&[1, 2], 1, true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert!(bounding_leap_used(&c));
        let mut c = bounding_leaper(&[1, 3], 1, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert!(bounding_leap_used(&c));

        let mut c = bounding_leaper(&[1], 1, false);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert!(!bounding_leap_used(&c) && !ignoring(&e));
        // Declared with the skill already used: the modifiers count (a 3 fails at 4+).
        let mut c = bounding_leaper(&[3], 0, true);
        c.pos.used[J as usize].insert(SkillId::BoundingLeap);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
        assert!(!ignoring(&e));
    }

    /// Two opposing tackle zones on the landing square (5+, with Leap 4+) and a team-mate with
    /// the ball who may be stalling (`would_end_of_turn_trigger_stalling_roll`).
    fn stalling_jumper(dice: &'static [i32], rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = jumper(dice, rerolls);
        for (s, x, y) in [(OPP, 8, 5), (OPP + 1, 8, 6)] {
            c.pos.board.set_coord(s, Coord::new(x, y));
            c.pos.board.set_state(s, PState(STANDING));
        }
        c.pos.board.set_coord(5, Coord::new(20, 10));
        c.pos.board.set_state(5, PState(STANDING | BIT_ACTIVE));
        c.pos.players[5].stats[stat::MA] = 6;
        c.pos.g.ball = Coord::new(20, 10);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = false;
        c.pos.turn[0].turn_nr = 3;
        c.pos.g.options |= crate::state::opt::ENABLE_STALLING_CHECK;
        assert_eq!(stalling_roll_at_end_of_turn(&c.pos, J), Some(true));
        c
    }

    /// step_jump.rs `a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake`: Leap counts
    /// only when chosen and is asked for; using it rescues the kept 4 (no die, no re-roll).
    /// Without the stalling condition Leap simply applies.
    #[test]
    fn a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake() {
        let mut c = stalling_jumper(&[4], 1);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((pending(&e), e.p[RR] >> STATUS_SHIFT & 7, e.p[RR] >> FMO_SHIFT & 3), (Some(SkillId::Leap), WAITING_FOR_SKILL_USE, 2));
        assert!(published(&fx).is_empty());
        // Another skill, or a move, waits on unchanged.
        let before = e;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Block as i16), &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::MOVE, 0, 0), &mut fx), Flow::Continue);
        assert!(e == before);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Leap as i16), &mut fx), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls, e.p[SELECTED], pending(&e)), (1, 1, SkillId::Leap as i16 + 1, None));
        assert_eq!(published(&fx), vec![(ParamKey::Jumped, 1)]);
        assert!(!c.pos.acting.flag(ap::JUMPING));
        // Without the stalling condition: 4+ is made at once.
        let mut c = stalling_jumper(&[4], 1);
        c.pos.turn[0].turn_nr = 7;
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Next);
        // A 2 is no use even with Leap: no question, the team re-roll is offered as ever (and
        // the re-rolled jump still counts Leap only when chosen: a 4 fails, then is asked).
        let mut c = stalling_jumper(&[2, 4], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((pending(&e), e.p[RR] >> STATUS_SHIFT & 7), (None, WAITING_FOR_RE_ROLL));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((pending(&e), c.pos.turn[0].rerolls, c.dice.main_calls()), (Some(SkillId::Leap), 0, 2));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Leap as i16), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// step_jump.rs `a_declined_free_skill_fails_the_jump`: nothing else is offered, not even
    /// the team re-roll.
    #[test]
    fn a_declined_free_skill_fails_the_jump() {
        let mut c = stalling_jumper(&[4], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::Leap as i16), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.main_calls(), e.p[DECLINED]), (1, 1, SkillId::Leap as i16 + 1));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::Jumped, v: 1 }));
        // (m37 r12) Two free skills to ask about (Leap and Very Long Legs): the first in the
        // player's list is asked (`find_free_skills`), Leap for a Slann (`Players::skill_before`).
        let mut c = stalling_jumper(&[4], 1);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::VeryLongLegs);
        c.pos.players[J as usize].set_skills(skills);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(pending(&e), Some(SkillId::Leap));
    }

    /// jump_modifier_selection_service.rs `find_declared` (:89-100,
    /// `prevents_free_skill_effect(skill_to_cancel_property(makesJumpingHarder))`): with the free
    /// modifiers optional, Pogo ignores the tackle zones and cancels Prehensile Tail only when
    /// selected. Two tackle zones on the landing square, a Prehensile Tail next to the start:
    /// AG3 + 2 + 1 = 6+ without Pogo, 3+ with it (4+ if it did not cancel the tail). A kept 4
    /// asks for Pogo, which rescues it.
    #[test]
    fn pogo_cancels_prehensile_tail_only_when_selected() {
        let pogo = |dice: &'static [i32]| {
            let mut c = stalling_jumper(dice, 0);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Pogo);
            c.pos.players[J as usize].set_skills(skills);
            let mut tail = SkillSet::EMPTY;
            tail.insert(SkillId::PrehensileTail);
            c.pos.players[OPP as usize + 2] = PlayerData::new([6, 3, 3, 4, 8], tail, PropSet::EMPTY);
            c.pos.board.set_coord(OPP + 2, Coord::new(4, 5));
            c.pos.board.set_state(OPP + 2, PState(STANDING));
            c
        };
        let c = pogo(&[]);
        assert!(c.pos.players[J as usize].has_prop(prop::CANCELS_MAKES_JUMPING_HARDER));
        let (from, to) = (Coord::new(5, 5), Coord::new(7, 5));
        let free = free_skills(&c.pos).unwrap();
        assert_eq!(free[0], Some(SkillId::Pogo));
        assert_eq!(minimum_with(&c.pos, from, to, true, &free, 0, false), 6);
        assert_eq!(minimum_with(&c.pos, from, to, true, &free, 1, false), 3);
        // Not optional: Pogo applies, the tail is cancelled.
        assert_eq!(minimum_with(&c.pos, from, to, false, &free, 0, false), 3);
        assert_eq!(minimum_roll(&c.pos, from, to, false), 3);
        let mut c = pogo(&[4]);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(pending(&e), Some(SkillId::Pogo));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Pogo as i16), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::Jumped, 1)]);
    }

    /// `set_parameter_move_start_accepted`, `set_parameter_goto_label_on_failure_accepted`.
    #[test]
    fn set_parameter_move_start_and_failure_label_accepted() {
        let mut e = Entry::new(StepId::Jump);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::GotoLabelOnFailure, Label::STEADY_FOOTING as i32), Recv::Pass);
        assert_eq!(give(ParamKey::MoveStart, Coord::new(5, 5).pack() as i32), Recv::Pass);
        assert_eq!(give(ParamKey::UsingDivingTackle, 0), Recv::Pass);
        // (m37 r9) `usingDivingTackle` is held.
        assert_eq!(give(ParamKey::UsingDivingTackle, 1), Recv::Pass);
        assert_eq!(using_dt(&e), Some(true));
        let mut f = Entry::new(StepId::Jump);
        set_param(&mut f, &Param { key: ParamKey::UsingDivingTackle, v: 0 });
        assert_eq!(using_dt(&f), Some(false));
        assert_eq!(e.p[..2], [Label::STEADY_FOOTING as i16, Coord::new(5, 5).pack() + 1]);
        assert_eq!(e.p[ROLL] & !(3 << DT_SHIFT), 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
    }
}
