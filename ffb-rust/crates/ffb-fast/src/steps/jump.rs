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
//! Unported, with the free modifiers optional: two free skills to ask about (their order in the
//! player's list is not held), several skills with Pogo's property or that cancel Prehensile
//! Tail, a Diving Tackle an opponent could declare on a failed roll. Always: a failed roll of a player with Consummate Professional, or one the
//! unused skill that ignores the jump modifiers after the roll (Swift as the Breeze) would save
//! (the rescue options; without an option that skill changes nothing), a successful roll an eligible Diving Tackle player could answer (the
//! opposing coach's choice), an offer `reroll::offer_with` does not decide or that only a
//! single-die skill raises (the offered skill is not held), a player choice, and a re-roll
//! answer while no jump re-roll is under way. A skill answer that does not name the pending
//! free skill, and any other command, wait on with nothing changed, whatever the step waits
//! for (the engine's `_ => cont()`).
//!
//! Payload: the failure label, the move start (`steps::sq_word`, 0 = none), the roll with the
//! pending free skill, the re-roll state with the status, `freeModifiersOptional` and the
//! Bounding Leap in use ([`RR`]),
//! the selected and the declined free skill. The flags of Diving Tackle and the modifier choice
//! are never set on a ported path: `UNSET`.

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
    reroll::source_field(RR, 0),
    Field::new("status", RR, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 3),
    Field::new("freeModifiersOptional", RR, FieldKind::Bool, 0).plus_one().packed(FMO_SHIFT, 2),
    Field::flag("usingModifierIgnoringSkillBeforeRoll", RR).packed(IGNORE_SHIFT, 1),
    Field::new("selectedAgilityModifierSkills", SELECTED, FieldKind::SkillList, 0).plus_one(),
    Field::new("declinedAgilityModifierSkills", DECLINED, FieldKind::SkillList, 0).plus_one(),
];
/// The keys of both JSON forms of the engine step (before and after its first run) that no
/// ported path sets.
pub const UNSET: &[&str] = &[
    "playerIdSingleUseReRoll",
    "usingDivingTackle",
    "alreadyReported",
    "usingModifierIgnoringSkill",
    "dtRerollAsked",
    "modifierChoiceOffered",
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
    // The answer to the offer: no source (declined) or a source that does not work fails.
    if reroll::action_of(e.p[RR], 0) == action::JUMP {
        let src = reroll::source_of(e.p[RR], 0);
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
    }
    leap(ctx, e, fx, true)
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
    e.p[ROLL] = (e.p[ROLL] & ROLL_MASK) | (skill_word(s) << PENDING_SHIFT);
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
fn minimum_with(pos: &Position, from: Coord, to: Coord, fo: bool, free: &[Option<SkillId>; 3], selected: u8) -> i32 {
    let p = &pos.players[pos.acting.slot as usize];
    let on = |i: usize| free[i].is_some() && (!fo || selected & (1 << i) != 0);
    let sum = if fo && p.has_prop(prop::CANCELS_MAKES_JUMPING_HARDER) {
        // `prevents_free_skill_effect(skill_to_cancel_property(makesJumpingHarder))`: with the
        // free modifiers optional the skill that cancels Prehensile Tail (bb2025: Pogo, one
        // skill, checked at the leap) cancels it only when selected, which only a free skill
        // can be.
        let cancel = reroll::only_skill_with(pos, pos.acting.slot, prop::CANCELS_MAKES_JUMPING_HARDER).flatten();
        let cancelled = cancel.is_some() && (0..3).any(|i| free[i] == cancel && selected & (1 << i) != 0);
        optional_sum(pos, from, to, on(0), on(1), on(2), cancelled)
    } else {
        jump_modifier_sum(pos, from, to, on(0), on(1), false, on(2), 0, 0)
    };
    (p.stats[stat::AG] as i16 + sum).max(2) as i32
}

/// `find_declared`'s sum (`moves::jump_modifier_sum`, no Consummate Professional, nothing
/// before it) with Prehensile Tail cancelled only when `cancelled`: the tackle zones
/// (`max(from, to)`, unless `pogo`), Prehensile Tail (+1 for any number of opposing players
/// with it and tackle zones next to `from`), Very Long Legs (-1, `vll`), Leap (-1, `leap`) by
/// the sum and the count.
fn optional_sum(pos: &Position, from: Coord, to: Coord, pogo: bool, vll: bool, leap: bool, cancelled: bool) -> i16 {
    let slot = pos.acting.slot;
    let opp_home = !crate::board::is_home_slot(slot);
    let mut sum = 0i16;
    let mut count = 0i16;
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
    if leap && (sum > 1 || (sum > 0 && count > 1)) {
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

/// The jump minimum with every free skill applying (the free modifiers not optional).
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
/// order in the player's list is not held).
fn free_candidate(pos: &Position, e: &Entry, from: Coord, to: Coord, free: &[Option<SkillId>; 3], selected: u8) -> Result<Option<SkillId>, ()> {
    let slot = pos.acting.slot as usize;
    let roll = (e.p[ROLL] & ROLL_MASK) as i32;
    let base = minimum_with(pos, from, to, true, free, selected);
    let mut available = 0u8;
    for i in 0..3 {
        let Some(s) = free[i] else { continue };
        if pos.used[slot].has(s) || pos.acting.used_skills.has(s) {
            continue;
        }
        if minimum_with(pos, from, to, true, free, selected | 1 << i) < base {
            available |= 1 << i;
        }
    }
    if available == 0 || roll <= 0 || !reroll::skill_roll_successful(roll, minimum_with(pos, from, to, true, free, selected | available)) {
        return Ok(None);
    }
    let declined = word_skill(e.p[DECLINED]);
    let mut found = None;
    for i in 0..3 {
        if available & (1 << i) != 0 && free[i] != declined {
            if found.is_some() {
                return Err(());
            }
            found = free[i];
        }
    }
    Ok(found)
}

/// `leap_1121` for the ported paths; `roll`: the die is rolled (else the kept roll is judged
/// again, after a free modifier skill was answered).
fn leap<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, roll: bool) -> Flow {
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
        minimum_with(pos, from, to, true, &free, selected)
    } else {
        // (A selected or declined free skill only exists while they are optional.)
        if e.p[SELECTED] != 0 || e.p[DECLINED] != 0 || pending(e).is_some() {
            return Flow::Unported;
        }
        minimum_roll(pos, from, to)
    };
    if roll {
        e.p[ROLL] = (e.p[ROLL] & !ROLL_MASK) | ctx.dice.d6(RollKind::Other) as i16;
    }
    let pos = &mut ctx.pos;
    if reroll::skill_roll_successful((e.p[ROLL] & ROLL_MASK) as i32, minimum) {
        // `check_diving_tackle_1121`: an eligible tackler is always asked.
        if jump_tackle_pending(pos, from, to) {
            return Flow::Unported;
        }
        set_status(e, SUCCESS);
        spend_bounding_leap(pos, e);
        crate::acting::set_jumping(pos, false);
        fx.publish(ParamKey::Jumped, 1);
        return Flow::Next;
    }
    // The rescue options (`find_options_1121`) are not held: Consummate Professional, or an
    // option of the after-roll modifier-ignoring skill (Swift as the Breeze).
    let p = &pos.players[slot as usize];
    if p.has_skill(SkillId::ConsummateProfessional) {
        debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    match ignore_after_roll_option(pos, e, ignore, minimum) {
        Some(false) => {}
        _ => return Flow::Unported,
    }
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
        spend_bounding_leap(pos, e);
        return handle_failure(pos, e, fx);
    }
    if fo {
        // `ask_for_free_modifier_skill` (the Diving Tackle an opponent could still declare
        // would join its modifiers: not held), then a declined free skill fails on purpose.
        if jump_tackle_pending(pos, from, to) {
            return Flow::Unported;
        }
        if pending(e).is_none() {
            match free_candidate(pos, e, from, to, &free, selected) {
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
        match reroll::offer_with(pos, false) {
            // (m37 r6, class a) `reroll::offer_with` decides every offer since m37: no offer.
            Offer::Unknown => debug_assert!(false, "reroll::offer_with undecided"),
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

/// Whether `find_options_1121` holds an option of the after-roll modifier-ignoring skill (Swift
/// as the Breeze, `canChooseToIgnoreJumpModifierAfterRoll`) for the failed kept roll, the player
/// without Consummate Professional (the only other non-free candidate): none with the declared
/// Bounding Leap in use or a declined free skill (no options then); else the skill, unused in his
/// own set and the activation's, lowers the minimum (to `max(2, AG)`, `minimum_roll` with it)
/// below `minimum`, and the roll succeeds against that. (`modifierChoiceOffered` is false on
/// every ported path.) `None`: not decided here (several such skills, or one of REGULAR usage,
/// which would be a free skill).
fn ignore_after_roll_option(pos: &Position, e: &Entry, ignore: bool, minimum: i32) -> Option<bool> {
    let slot = pos.acting.slot;
    let skill = match reroll::only_skill_with(pos, slot, prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL)? {
        None => return Some(false),
        Some(s) => s,
    };
    if !reroll::tracked(skill) {
        return None;
    }
    if ignore || e.p[DECLINED] != 0 || pos.used[slot as usize].has(skill) || pos.acting.used_skills.has(skill) {
        return Some(false);
    }
    let without = (pos.players[slot as usize].stats[stat::AG] as i32).max(2);
    Some(without < minimum && reroll::skill_roll_successful((e.p[ROLL] & ROLL_MASK) as i32, without))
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
    // pre-roll skill question, which is not held): nothing changes. (The modifier choice has no
    // fast action kind.)
    if !matches!(a.kind, act::USE_RE_ROLL | act::DECLINE_RE_ROLL | act::USE_SKILL | act::SELECT_PLAYER | act::SELECT_NONE) {
        return Flow::Continue;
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
        let pos = &ctx.pos;
        if !pos.acting.flag(ap::JUMPING) || !can_still_jump(pos) {
            return Flow::Next;
        }
        return leap(ctx, e, fx, false);
    }
    if reroll::action_of(e.p[RR], 0) != action::JUMP {
        return Flow::Unported;
    }
    match a.kind {
        // A bare accept is the offered team re-roll.
        act::USE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::TEAM),
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
        // The player choice (Diving Tackle) is not held.
        act::SELECT_PLAYER | act::SELECT_NONE => return Flow::Unported,
        _ => return Flow::Continue,
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::MoveStart => e.p[MOVE_START] = crate::steps::sq_word(Coord::unpack(p.v as i16)),
        // `Some(v)`: the payload has no word for it. (m37 round 4, class a) True never comes:
        // USING_DIVING_TACKLE is published by DivingTackle and by the Jump step itself, and both
        // reach only the steps after the Jump of their Move sequence (the Jump was popped); the
        // steps above a Jump (InitMoving to Tentacles) do not publish it. A debug assertion (off
        // in the unit tests); the value is ignored.
        ParamKey::UsingDivingTackle => {
            #[cfg(not(test))]
            debug_assert!(p.v == 0, "Jump: USING_DIVING_TACKLE true");
        }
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
    /// (a 3 with a tackle zone, 4+) is the modifier choice, not held; a used skill offers nothing.
    #[test]
    fn swift_as_the_breeze_without_an_option_changes_nothing() {
        let swift = |dice: &'static [i32], rerolls: i8, tz: bool| {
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
        };
        assert!(swift(&[], 0, false).pos.players[J as usize].has_prop(prop::CAN_CHOOSE_TO_IGNORE_JUMP_MODIFIER_AFTER_ROLL));
        let mut c = swift(&[1], 0, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
        let mut c = swift(&[2], 1, false);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Continue);
        let mut c = swift(&[3], 0, true);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Unported);
        let mut c = swift(&[3], 0, true);
        c.pos.used[J as usize].insert(SkillId::SwiftAsTheBreeze);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Goto(Label::STEADY_FOOTING));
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

    /// `diving_tackle_is_always_asked`: an eligible tackler next to the start is not held.
    #[test]
    fn diving_tackle_is_unported() {
        let mut c = jumper(&[6], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::DivingTackle);
        c.pos.players[OPP as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        c.pos.board.set_coord(OPP, Coord::new(4, 5));
        c.pos.board.set_state(OPP, PState(STANDING));
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Unported);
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
        // Two free skills to ask about (Leap and Very Long Legs): their order is not held.
        let mut c = stalling_jumper(&[4], 1);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Leap);
        skills.insert(SkillId::VeryLongLegs);
        c.pos.players[J as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Unported);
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
        assert_eq!(minimum_with(&c.pos, from, to, true, &free, 0), 6);
        assert_eq!(minimum_with(&c.pos, from, to, true, &free, 1), 3);
        // Not optional: Pogo applies, the tail is cancelled.
        assert_eq!(minimum_with(&c.pos, from, to, false, &free, 0), 3);
        assert_eq!(minimum_roll(&c.pos, from, to), 3);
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
        // (class a) True, which cannot come, is ignored.
        assert_eq!(give(ParamKey::UsingDivingTackle, 1), Recv::Pass);
        assert_eq!(e.p[..3], [Label::STEADY_FOOTING as i16, Coord::new(5, 5).pack() + 1, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[MOVE_START], 0);
    }
}
