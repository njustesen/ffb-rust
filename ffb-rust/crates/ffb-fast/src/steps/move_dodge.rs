//! bb2025 `StepMoveDodge`: `ffb-engine/src/step/bb2025/move_/step_move_dodge.rs`, the flow of
//! the newest revision (`execute_step_1121`, `dodge_1121`, `diving_tackle_look_ahead`,
//! `handle_status`), with the modifiers of
//! `ffb-engine/src/util/dodge_modifier_selection_service.rs` for no selected skill.
//!
//! Ported: no dodge; a dodge roll that succeeds; the second evaluation of the kept die after
//! Diving Tackle was decided or the modifier choice was offered.
//!
//! The modifier choice (`offer_rescue`, `has_modifier_option`): when an unused Break Tackle
//! or an unused skill that ignores the dodge modifiers would turn the die into a success
//! (against the Diving Tackle that is declared or could still come), the dialog is raised
//! whatever else it lists, MODIFIER_CHOICE_OFFERED true is published and the step waits, with
//! DODGE as the re-rolled action when a re-roll is possible and the roll failed. The agents
//! never choose a modifier: a decline evaluates the die as it lies (no second offer), a bare
//! accept is the re-roll the dialog lists (a failed Loner roll keeps the die).
//!
//! A success an eligible Diving Tackle could flip (`diving_tackle_look_ahead`): the same
//! dialog with the re-roll (the Dodge skill is offered, not used on its own), marked offered,
//! with no re-rolled action; without anything to offer, and after a decline, the success stands.
//!
//! A failed roll with no modifier option, in the engine's order, while no re-roll was
//! used for this dodge and Diving Tackle is not decided yet:
//!
//! 1. the re-rolled action becomes DODGE;
//! 2. an unused Dodge skill in a REGULAR, BLITZ or pass-block turn mode, with no opposing
//!    player with tackle zones next to the square left who cancels it (Tackle), is used without
//!    asking when ending the turn now would not make a team-mate roll for stalling (when it
//!    would, the dialog of 3 lists the skill): re-roll
//!    used, the source becomes Dodge, the skill is marked, one more d6 (DODGE_ROLL and
//!    MODIFIER_CHOICE_OFFERED false are published again);
//! 3. else the re-roll dialog (`reroll::choice`; a cancelled Dodge is not its skill): the step
//!    waits with no source, the failed roll kept. A decline falls. A bare accept names the team
//!    re-roll when the dialog lists one (or the mascot), else the dialog's skill; the source is
//!    used (the Loner roll for the team's) and, when that works, re-roll used is set and one
//!    more d6 is rolled; when not, the fall;
//! 4. else the fall.
//!
//! A failed roll after a re-roll, or once Diving Tackle is decided, falls. The fall: the
//! steady-footing context "fall of type DropDodge" is published and the step goes to its
//! failure label.
//!
//! The arm bar player of the fall ("DropDodgeForSpp"): the one opposing arm bar player next
//! to the square left; with several the step waits for the other coach's choice, and the
//! answer (a player or nobody; the engine step takes it whatever it waits for) runs
//! `execute_step_1121` again: the fall with the player named, or, when DODGE is not the
//! re-rolled action or the modifier choice is open without a source, the die evaluated again
//! (a fresh die with Diving Tackle undecided and no choice offered), with no further offer.
//!
//! Unported: the answer that chooses modifier skills (`ReRollModifierChoice`, no action for
//! it) and with it the selected skills, a bare accept of a dialog that lists no re-roll, a
//! stalling roll at step 2 the route search does not
//! decide, a dialog or a bare accept that
//! `reroll::choice` does not decide (Pro, a single-die skill), a command other than the two
//! answers, and no acting player.
//!
//! Payload: the failure label, from, to (`steps::sq_word`, 0 = none), the dodge roll, using
//! diving tackle (1 = `Some(true)`), re-roll used (bit 0 of its word, the re-roll state above
//! it, [`RR_SHIFT`], and [`OFFERED`] above that). `Entry::phase`: [`BUILT`] when a sequence gave the failure label
//! (nothing reads it), [`DT_SET`] when `using_diving_tackle` is `Some(..)` (USING_DIVING_TACKLE
//! arrived; the engine writes the JSON key only then, so it loads from JSON too).
//! Not held: break tackle, the modifying and modifier-ignoring skills, the selected modifier
//! skills, the arm bar.

use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId, TurnMode};
use crate::geom::Coord;
use crate::injury::{fall, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::has_eligible_diving_tackler;
use crate::props::{prop, Prop};
use crate::reroll::{self, action, source, Bare, Choice};
use crate::rules::{act, Action, Ctx};
use crate::select::{has_ball, is_considered_stalling};
use crate::stack::Entry;
use crate::state::{ap, opt, stat, Position};
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const FROM: usize = 1;
pub const TO: usize = 2;
/// The dodge roll in the low [`ROLL_BITS`] bits; above it `arm_bar_choice` ([`ARM_BAR_CHOICE`])
/// and `arm_bar_player_id` as slot + 1 (seven bits from [`ARM_BAR_SHIFT`], 0 = none).
pub const ROLL: usize = 3;
pub const ROLL_BITS: u8 = 4;
pub const ROLL_MASK: i16 = (1 << ROLL_BITS) - 1;
pub const ARM_BAR_CHOICE: i16 = 1 << ROLL_BITS;
pub const ARM_BAR_SHIFT: u8 = ROLL_BITS + 1;
pub const ARM_BAR_MASK: i16 = 0x7f << ARM_BAR_SHIFT;
/// Bit 12 of the [`ROLL`] word: the step waits for the other coach's Arm Bar choice
/// (`fail_dodge` with several Arm Bar players, the ARM_BAR player-choice dialog shown). Set at
/// that wait, cleared by the choice (SELECT_PLAYER, SELECT_NONE) and by a re-roll offer shown
/// again. No JSON key: the bridge loads it from the engine's open dialog.
pub const ARM_BAR_WAIT: i16 = 1 << 12;
pub const USING_DIVING_TACKLE: usize = 4;
/// Bit 0: re-roll used. From [`RR_SHIFT`]: the re-roll state (`reroll` payload convention).
pub const RE_ROLL_USED: usize = 5;
pub const RR_SHIFT: u8 = 1;
/// Bit of the [`RE_ROLL_USED`] word, above the re-roll state: `modifier_choice_offered` (the
/// dialog with the modifier options, or with the re-roll against a Diving Tackle that could
/// still come, was raised for the die that lies).
pub const OFFERED_BIT: u8 = RR_SHIFT + reroll::BITS;
pub const OFFERED: i16 = 1 << OFFERED_BIT;

pub const BUILT: u8 = 1;
pub const DT_SET: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::square("coordinateFrom", FROM),
    Field::square("coordinateTo", TO),
    Field::new("dodgeRoll", ROLL, FieldKind::Int, 0).packed(0, ROLL_BITS),
    Field::bit("armBarChoice", ROLL, ROLL_BITS),
    Field::new("armBarPlayerId", ROLL, FieldKind::Player, 0).plus_one().packed(ARM_BAR_SHIFT, 7),
    // The engine writes the key only while it holds a value: `DT_SET` loads with it.
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE).written(DT_SET),
    Field::bit("reRollUsed", RE_ROLL_USED, 0),
    reroll::action_field(RE_ROLL_USED, RR_SHIFT),
    reroll::source_field_named(RE_ROLL_USED, RR_SHIFT, SOURCE_NAMES),
    Field::bit("modifierChoiceOffered", RE_ROLL_USED, OFFERED_BIT),
];

/// The step's `reRollSource` names (index + 1): those of `reroll::SOURCE_NAMES` with the
/// drive bonus re-roll a command names ("Drive Bonus ReRoll", recorded as the command gave it)
/// in the last code, which is Mesmerising Dance there (it never re-rolls a dodge), and the Team
/// Mascot a command names ("Team Mascot") in the code of The Ballista (no dodge re-roll either).
/// (m37 r15) Pro alone ("Pro") and Pro with the team re-roll ("Pro TRR"), as a command names
/// them, take the codes of Sure Hands and Pass, which never re-roll a dodge (m37s_r14_chain: ten
/// MoveDodge waits recorded "Pro").
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Dodge", "Sure Feet", "Pro", "Pro TRR", "Team Mascot", "Drive Bonus ReRoll"];
/// The [`SOURCE_NAMES`] value of "Drive Bonus ReRoll".
pub const SRC_DRIVE_BONUS: i16 = 7;
/// The [`SOURCE_NAMES`] value of "Team Mascot".
pub const SRC_TEAM_MASCOT: i16 = 6;
/// The [`SOURCE_NAMES`] value of "Pro" (m37 r15).
pub const SRC_PRO: i16 = 4;
/// The [`SOURCE_NAMES`] value of "Pro TRR" (m37 r15).
pub const SRC_PRO_TRR: i16 = 5;

/// The source the engine step records for an accept (`handle_command_1121`: the command's
/// source, else the bare accept's `bare`), as a [`SOURCE_NAMES`] value; `None` for a named
/// source the names do not hold (the mascot and Pro compositions).
pub fn recorded_source(named: u16, bare: i16) -> Option<i16> {
    use reroll::named;
    match named {
        named::NONE => Some(bare),
        named::TEAM_RE_ROLL => Some(source::TEAM),
        named::DRIVE_BONUS => Some(SRC_DRIVE_BONUS),
        named::TEAM_MASCOT => Some(SRC_TEAM_MASCOT),
        named::PRO_ALONE => Some(SRC_PRO),
        n if n == named::PRO_ALONE | named::PART_TEAM => Some(SRC_PRO_TRR),
        n if n & !0xff == named::SKILL && ((n & 0xff) as usize) < SkillId::COUNT => {
            let s = reroll::source_of_skill(SkillId::ALL[(n & 0xff) as usize]);
            // (Sure Hands and Pass: their codes hold the Pro names here.)
            (s != source::NONE && s != source::MESMERISING_DANCE && s != source::THE_BALLISTA && s != source::SURE_HANDS && s != source::PASS)
                .then_some(s)
        }
        _ => None,
    }
}
pub const UNSET: &[&str] = &[
    "playerIdSingleUseReRoll",
    "usingBreakTackle",
    "usingModifyingSkill",
    "usingModifierIgnoringSkill",
    "rollModifiers",
    "dtRerollAsked",
    "selectedDodgeModifierSkills",
];

/// The key of [`UNSET`] that may be set all the same: `rollModifiers`, the names of the
/// modifiers of the last evaluation. The engine step writes them (they are set while it waits
/// for a re-roll answer) and never reads them.
pub const WRITTEN_ONLY: &[&str] = &["rollModifiers"];

/// `from_to`: the square left (square (0, 0) while none arrived, as the engine step reads it)
/// and the square entered (the square left while none arrived).
fn from_to(e: &Entry) -> (Coord, Coord) {
    let from = if e.p[FROM] == 0 { Coord::new(0, 0) } else { word_sq(e.p[FROM]) };
    (from, if e.p[TO] == 0 { from } else { word_sq(e.p[TO]) })
}

/// The dodge modifiers of the acting player for `from` → `to` with no skill selected and
/// without Diving Tackle: one per opposing tackle zone on `to` (not counting players without a
/// tackle zone for dodging; none for a dodger who ignores tackle zones when dodging), 1 when
/// an opponent with tackle zones on or next to `from` makes dodging harder, -1 each for Two
/// Heads and Titchy.
pub fn modifier_sum(pos: &Position, from: Coord, to: Coord) -> i32 {
    let slot = pos.acting.slot;
    let opp_home = !is_home_slot(slot);
    let marks = |c: Coord, p, want: bool| {
        if !c.is_on_pitch() {
            return false;
        }
        let s = pos.board.player_at(c);
        s != NO_SLOT
            && is_home_slot(s) == opp_home
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && pos.players[s as usize].has_prop(p) == want
    };
    let mut sum = 0;
    // `is_affected_by_tackle_zones`: no uncancelled ignoreTacklezonesWhenDodging (Stunty). No
    // BB2025 skill cancels the property (`SkillId::properties_for`), so having it decides.
    if !pos.players[slot as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        for c in to.neighbours() {
            if marks(c, prop::HAS_NO_TACKLEZONE_FOR_DODGING, false) {
                sum += 1;
            }
        }
    }
    let harder = prop::MAKES_DODGING_HARDER;
    if marks(from, harder, true) || from.neighbours().iter().any(|c| marks(*c, harder, true)) {
        sum += 1;
    }
    let p = &pos.players[slot as usize];
    if p.has_skill(SkillId::TwoHeads) {
        sum -= 1;
    }
    if p.has_skill(SkillId::Titchy) {
        sum -= 1;
    }
    sum
}

/// (F17.1) The modifiers of [`modifier_sum`] as `report::dodge_mod` bits (the report's list):
/// the tackle zones counted, the Prehensile Tails on or next to `from` counted (the engine names
/// the modifier by their number; it is 1 for any).
pub fn modifier_bits(pos: &Position, from: Coord, to: Coord) -> u64 {
    use crate::report::dodge_mod;
    let slot = pos.acting.slot;
    let opp_home = !is_home_slot(slot);
    let marks = |c: Coord, p, want: bool| {
        if !c.is_on_pitch() {
            return false;
        }
        let s = pos.board.player_at(c);
        s != NO_SLOT
            && is_home_slot(s) == opp_home
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && pos.players[s as usize].has_prop(p) == want
    };
    let mut bits = 0;
    if !pos.players[slot as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        let tz = to.neighbours().iter().filter(|c| marks(**c, prop::HAS_NO_TACKLEZONE_FOR_DODGING, false)).count() as u64;
        bits |= (tz << dodge_mod::TZ_SHIFT) & dodge_mod::TZ_MASK;
    }
    let harder = prop::MAKES_DODGING_HARDER;
    let pt = marks(from, harder, true) as u64 + from.neighbours().iter().filter(|c| marks(**c, harder, true)).count() as u64;
    bits |= (pt << dodge_mod::PT_SHIFT) & dodge_mod::PT_MASK;
    let p = &pos.players[slot as usize];
    if p.has_skill(SkillId::TwoHeads) {
        bits |= dodge_mod::TWO_HEADS;
    }
    if p.has_skill(SkillId::Titchy) {
        bits |= dodge_mod::TITCHY;
    }
    bits
}

/// `find_options(..)` is not empty: one of the acting player's unused skills with an optional
/// dodge modifier (Break Tackle: -3 with ST 5 or more, -2 with ST 4, else -1), or his unused
/// skill that ignores every dodge modifier (Diving Tackle's too), would turn `roll` into a
/// success. `base`: agility plus the modifiers that count without a selected skill, with the
/// Diving Tackle modifiers of the question. (A set of skills succeeds when one of its skills
/// does on its own or it holds an ignoring skill, which a single skill decides as well; a
/// single skill dropped as redundant has the modifier of a cheaper one that stays.)
fn has_modifier_option(pos: &Position, base: i32, roll: i32) -> bool {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    // `is_skill_used`: the activation's set or the player's own.
    let unused = |s: SkillId| p.has_skill(s) && !pos.used[slot as usize].has(s) && !pos.acting.used_skills.has(s);
    if unused(SkillId::BreakTackle) {
        let st = p.stats[stat::ST];
        let bonus = if st >= 5 { 3 } else if st == 4 { 2 } else { 1 };
        if reroll::skill_roll_successful(roll, (base - bonus).max(2)) {
            return true;
        }
    }
    if p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
        && reroll::skill_roll_successful(roll, (p.stats[stat::AG] as i32).max(2))
    {
        let mut i = 0;
        while i < SkillId::COUNT {
            let s = SkillId::ALL[i];
            i += 1;
            if unused(s) && crate::props::skill_props(s).has(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL) {
                return true;
            }
        }
    }
    false
}

/// Whether [`has_modifier_option`] can hold for some die and base: the acting player has an
/// unused Break Tackle, or the property to ignore the dodge modifiers with an unused skill that
/// has it. Read before a re-roll: the skills it reads are the ones a later die would test.
fn modifier_option_possible(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return false;
    }
    let p = &pos.players[slot as usize];
    let unused = |s: SkillId| p.has_skill(s) && !pos.used[slot as usize].has(s) && !pos.acting.used_skills.has(s);
    if unused(SkillId::BreakTackle) {
        return true;
    }
    if !p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL) {
        return false;
    }
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        i += 1;
        if unused(s) && crate::props::skill_props(s).has(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL) {
            return true;
        }
    }
    false
}

/// `start` / `execute_step_1121`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if !ctx.pos.acting.flag(ap::DODGING) {
        return Flow::Next;
    }
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Unported;
    }
    // A step is run again only as a fresh one (the kept die arrives as DODGE_ROLL): an entry
    // with a re-rolled action here waits for its answer.
    if reroll::action_of(e.p[RE_ROLL_USED], RR_SHIFT) != action::NONE {
        return Flow::Unported;
    }
    // `using_diving_tackle`: decided (true / false) or not yet. Undecided and with no modifier
    // choice offered for the kept die, the die is rolled.
    let decided = e.p[USING_DIVING_TACKLE] != 0 || e.phase & DT_SET != 0;
    let offered = e.p[RE_ROLL_USED] & OFFERED != 0;
    dodge(ctx, e, fx, !decided && !offered)
}

/// `handle_command_1121`, the two answers to the dialog, then `execute_step_1121`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    let w = e.p[RE_ROLL_USED];
    let decided = e.p[USING_DIVING_TACKLE] != 0 || e.phase & DT_SET != 0;
    let offered = w & OFFERED != 0;
    let (was_action, was_source) = (reroll::action_of(w, RR_SHIFT), reroll::source_of(w, RR_SHIFT));
    // The dialogs this step raises: the plain re-roll dialog (DODGE as the re-rolled action, no
    // source yet, no re-roll used, Diving Tackle undecided), or one with the modifier choice
    // offered.
    let plain = was_action == action::DODGE && was_source == source::NONE && w & 1 == 0 && !decided;
    // A move command is none of the step's (`handle_command_1121`'s last arm): it changes
    // nothing and the step waits on, whatever the acting player's state (the arm reads none).
    if a.kind == act::MOVE {
        return Flow::Continue;
    }
    if slot == NO_SLOT || !ctx.pos.acting.flag(ap::DODGING) {
        return Flow::Unported;
    }
    // The answer to the arm bar choice (the engine step takes it whatever it waits for): the
    // player named, or nobody, and the choice is made; then `execute_step_1121`. With DODGE as
    // the re-rolled action the dodger falls, unless the modifier choice was offered and no
    // source is set; else the die that lies is evaluated again, or, with Diving Tackle
    // undecided and no choice offered, a fresh die is rolled.
    if matches!(a.kind, act::SELECT_PLAYER | act::SELECT_NONE) {
        if e.p[ROLL] & (ARM_BAR_CHOICE | ARM_BAR_MASK) != 0 {
            return Flow::Unported;
        }
        let named = if a.kind == act::SELECT_PLAYER { a.a + 1 } else { 0 };
        if !(0..=crate::board::SLOTS as i16).contains(&named) {
            return Flow::Unported;
        }
        e.p[ROLL] = (e.p[ROLL] & !ARM_BAR_WAIT) | ARM_BAR_CHOICE | named << ARM_BAR_SHIFT;
        if was_action == action::DODGE && !(offered && was_source == source::NONE) {
            return fail_dodge(ctx, e, fx);
        }
        return dodge(ctx, e, fx, !decided && !offered);
    }
    if !(offered || plain) || e.p[ROLL] & (ARM_BAR_CHOICE | ARM_BAR_MASK) != 0 {
        return Flow::Unported;
    }
    let accept = match a.kind {
        act::DECLINE_RE_ROLL => false,
        act::USE_RE_ROLL => true,
        _ => return Flow::Unported,
    };
    // `set_re_rolled_dodge`, and the source the answer names (none for a decline).
    reroll::set_action(&mut e.p[RE_ROLL_USED], RR_SHIFT, action::DODGE);
    // `src`: the source the step records; `use_src`: the one it hands to `use_reroll` (which
    // spends the command's named source first, `reroll::named`).
    let mut src = source::NONE;
    let mut use_src = source::NONE;
    if accept {
        // Whether the dialog allowed a re-roll (`re_roll_possible` when it was raised: nothing
        // decided, no re-roll used, and DODGE not re-rolled before; the dialog of a failed roll
        // sets the action itself, with no source). One that did not lists the modifier options
        // alone (no team property, no skill), and the engine reads a bare accept of it as the
        // team re-roll ("TRR").
        let allowed = !decided && w & 1 == 0 && (was_action == action::NONE || was_source == source::NONE);
        use_src = if !allowed {
            source::TEAM
        } else if ctx.pos.g.named_re_roll != reroll::named::NONE {
            // A named source: `use_reroll` spends it first, whatever the step hands it, and
            // the bare accept's source is not read.
            source::TEAM
        } else {
            // The bare accept: the offered team re-roll, else the offered re-roll skill, else
            // (a dialog the modifier options alone raised) "TRR". The dialog is the one
            // `offer_rescue` raised from this position.
            let (from, _) = from_to(e);
            match reroll::choice(&ctx.pos, action::DODGE, dodge_skill_canceled(&ctx.pos, from)) {
                Choice::Asked(Bare::Team) | Choice::None => source::TEAM,
                Choice::Asked(Bare::Skill(skill)) => reroll::source_of_skill(skill),
                _ => return Flow::Unported,
            }
        };
        src = match recorded_source(ctx.pos.g.named_re_roll, use_src) {
            Some(s) => s,
            None => {
                // A name the payload does not hold (the mascot with a team part, a skill that is no
                // re-roll source such as Break Tackle): the step records it only if it waits
                // again, and then the answer is unported. (m37 bias self-play, dwarf v human
                // seed 970370) It waits again only for the modifier choice of the re-rolled die
                // (`has_modifier_option`: an unused Break Tackle, or an unused skill that may
                // ignore the dodge modifiers): when the dodger holds one, the answer is refused
                // here, before any die, so that it is refused at the decision (class d) and not
                // after the re-roll's die.
                // (12-29) Or the Arm Bar choice of a failed re-roll (`arm_bar_wait_possible`).
                if modifier_option_possible(&ctx.pos) || arm_bar_wait_possible(&ctx.pos, e) {
                    return Flow::Unported;
                }
                let flow = re_roll_answer(ctx, e, fx, offered, decided, use_src, use_src);
                if flow == Flow::Continue {
                    // (class a) The step waits again only for the modifier choice, which needs
                    // a skill `modifier_option_possible` found unused before the re-roll.
                    debug_assert!(false, "MoveDodge: an unrecorded source waits again with no modifier skill and no Arm Bar choice (entry {:?} phase {})", e.p, e.phase);
                    return Flow::Unported;
                }
                return flow;
            }
        };
    }
    re_roll_answer(ctx, e, fx, offered, decided, src, use_src)
}

/// The re-roll answer of [`command`] past the choice of the source: `src` recorded, `use_src`
/// handed to `use_reroll`.
fn re_roll_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, offered: bool, decided: bool, src: i16, use_src: i16) -> Flow {
    let mut src = src;
    reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, src);
    if !(offered && src == source::NONE) {
        if src == source::NONE {
            return fail_dodge(ctx, e, fx);
        }
        match reroll::use_source(&mut ctx.pos, &mut ctx.dice, use_src) {
            None => return Flow::Unported,
            // The Loner roll failed: with the modifier choice offered the die that was rolled
            // is evaluated again, else the dodger falls.
            Some(false) => {
                if !offered {
                    return fail_dodge(ctx, e, fx);
                }
                src = source::NONE;
                reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, src);
            }
            Some(true) => e.p[RE_ROLL_USED] |= 1,
        }
    }
    let re_rolled = src != source::NONE;
    dodge(ctx, e, fx, re_rolled || (!decided && !offered))
}

/// `StallingExtension::would_end_of_turn_trigger_stalling_roll(game, excluded)`: in a regular
/// turn up to turn 6 with the stalling check on, a team-mate of `excluded` (of the playing team
/// for `NO_SLOT`) holds the ball, is active and is considered stalling. Always `Some` since m37
/// r7: `is_considered_stalling` refuses a kick-off return (never here: the turn is regular) and a
/// Squig Rage carrier (refused at entry, `entry::class_c`).
pub(crate) fn stalling_roll_at_end_of_turn(pos: &Position, excluded: Slot) -> Option<bool> {
    const LAST_STALLING_TURN: i16 = 6;
    let turn = &pos.turn[!pos.g.home_playing as usize];
    if pos.g.turn_mode != TurnMode::Regular
        || pos.g.options & opt::ENABLE_STALLING_CHECK == 0
        || turn.turn_nr > LAST_STALLING_TURN
    {
        return Some(false);
    }
    let home = if excluded == NO_SLOT { pos.g.home_playing } else { is_home_slot(excluded) };
    let first = if home { 0 } else { TEAM_SLOTS };
    let mut i = first;
    while i < first + TEAM_SLOTS {
        let mate = i as Slot;
        i += 1;
        if mate == excluded || !has_ball(pos, mate) || !pos.board.state(mate).is_some_and(|s| s.is_active()) {
            continue;
        }
        match is_considered_stalling(pos, mate) {
            Ok(false) => {}
            Ok(true) => return Some(true),
            Err(_) => {
                // (m37 r7) Only a Squig Rage carrier: the kick-off return branch needs a
                // KickoffReturn turn mode, and the turn is regular here.
                debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
            }
        }
    }
    Some(false)
}

/// `find_adjacent_opposing_players_with_property(game, acting, from, property, false)` is not
/// empty: an opponent with tackle zones on a square next to `from` has the property.
fn opponent_next_to(pos: &Position, from: Coord, property: Prop) -> bool {
    let opp_home = !is_home_slot(pos.acting.slot);
    from.neighbours().iter().any(|c| {
        if !c.is_on_pitch() {
            return false;
        }
        let s = pos.board.player_at(*c);
        s != NO_SLOT
            && is_home_slot(s) == opp_home
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && pos.players[s as usize].has_prop(property)
    })
}

/// `find_skill_reroll_source_regular_blitz_or_pass_block(game, "DODGE")`: the unused Dodge
/// skill in a turn mode that lets it re-roll.
fn dodge_skill(pos: &Position) -> Option<SkillId> {
    if !matches!(
        pos.g.turn_mode,
        TurnMode::Regular | TurnMode::Blitz | TurnMode::PassBlock | TurnMode::DumpOffPassBlock
    ) {
        return None;
    }
    reroll::unused_action_skill(pos, action::DODGE)
}

/// `canceled` of `offer_rescue`: there is such a skill and `uncanceled_dodge_reroll_source`
/// drops it.
pub fn dodge_skill_canceled(pos: &Position, from: Coord) -> bool {
    dodge_skill(pos).is_some() && opponent_next_to(pos, from, prop::CANCELS_CAN_REROLL_DODGE)
}

/// `dodge_1121(do_roll)` and `handle_status`.
fn dodge<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, do_roll: bool) -> Flow {
    let slot = ctx.pos.acting.slot;
    let using_dt = e.p[USING_DIVING_TACKLE] != 0;
    let decided = using_dt || e.phase & DT_SET != 0;
    if do_roll {
        let roll = ctx.dice.d6(RollKind::Dodge);
        e.p[ROLL] = (e.p[ROLL] & !ROLL_MASK) | roll as i16;
        fx.publish(ParamKey::DodgeRoll, roll);
        // A fresh die may be improved by the very same skills again.
        e.p[RE_ROLL_USED] &= !OFFERED;
        fx.publish(ParamKey::ModifierChoiceOffered, 0);
    }
    let pos = &mut ctx.pos;
    let p = &pos.players[slot as usize];
    let (from, to) = from_to(e);
    let base = p.stats[stat::AG] as i32 + modifier_sum(pos, from, to);
    let roll = (e.p[ROLL] & ROLL_MASK) as i32;
    let w = e.p[RE_ROLL_USED];
    let offered = w & OFFERED != 0;
    let arm_bar_choice = e.p[ROLL] & ARM_BAR_CHOICE != 0;
    // The Diving Tackle modifier of the evaluation that is rescued: the declared one, or (a
    // success) the one an eligible tackler could still declare.
    let mut dt = if using_dt { 2 } else { 0 };
    // `ReportDodgeRoll` (bb2025 `dodge_1121`: only for a die rolled here).
    if D::RECORDS && do_roll {
        let minimum = (base + dt).max(2);
        let w = e.p[RE_ROLL_USED];
        let re_rolled = reroll::action_of(w, RR_SHIFT) == action::DODGE && reroll::source_of(w, RR_SHIFT) != source::NONE;
        let mods = modifier_bits(pos, from, to) | if using_dt { crate::report::dodge_mod::DIVING_TACKLE } else { 0 };
        ctx.dice.report(crate::report::Rep::Roll {
            id: crate::report::RollId::Dodge,
            slot,
            ok: reroll::skill_roll_successful(roll, minimum),
            roll: roll as i8,
            minimum: minimum as i8,
            re_rolled,
            mods,
        });
    }
    let due_to_diving_tackle = reroll::skill_roll_successful(roll, (base + dt).max(2));
    if due_to_diving_tackle {
        // `diving_tackle_look_ahead`
        let threat = !decided
            && !offered
            && has_eligible_diving_tackler(pos, from, to)
            && !reroll::skill_roll_successful(roll, (base + 2).max(2));
        if !threat {
            return succeed(e, fx);
        }
        dt = 2;
    }
    // `offer_rescue`.
    if offered || arm_bar_choice {
        return if due_to_diving_tackle { succeed(e, fx) } else { failure(ctx, e, fx) };
    }
    // An opponent who has not been asked yet declares Diving Tackle right after the dodge was
    // rescued, so its modifier is part of the roll the offered modifiers have to beat.
    if !due_to_diving_tackle && !decided && has_eligible_diving_tackler(pos, from, to) {
        dt = 2;
    }
    let options = has_modifier_option(pos, base + dt, roll);
    let re_roll_possible = !decided && w & 1 == 0 && reroll::action_of(w, RR_SHIFT) != action::DODGE;
    let canceled = re_roll_possible && dodge_skill_canceled(pos, from);
    if options {
        // The options alone justify the dialog, so it is always shown. What it lists beside
        // them has to be known for the answer.
        // (m37 r6, class a) `reroll::choice` is Unknown only for an acting player off the
        // playing team, which play never makes (the fast path's random positions do).
        if re_roll_possible && reroll::choice(pos, action::DODGE, canceled) == Choice::Unknown {
            #[cfg(not(test))]
            debug_assert!(false, "MoveDodge: a dodger off the playing team");
            return Flow::Unported;
        }
        if !due_to_diving_tackle && re_roll_possible {
            reroll::set_action(&mut e.p[RE_ROLL_USED], RR_SHIFT, action::DODGE);
        }
        e.p[RE_ROLL_USED] |= OFFERED;
        e.p[ROLL] &= !ARM_BAR_WAIT;
        fx.publish(ParamKey::ModifierChoiceOffered, 1);
        if D::RECORDS {
            crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
        }
        return Flow::Continue;
    }
    if re_roll_possible {
        if !due_to_diving_tackle {
            reroll::set_action(&mut e.p[RE_ROLL_USED], RR_SHIFT, action::DODGE);
            if let (Some(skill), false) = (dodge_skill(pos), canceled) {
                // The coach decides himself when the fall would cost a team-mate a stalling roll:
                // then the dialog below lists the skill.
                match stalling_roll_at_end_of_turn(pos, slot) {
                    Some(false) => {
                        e.p[RE_ROLL_USED] |= 1;
                        reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, reroll::source_of_skill(skill));
                        // The result of `use_reroll` is not read.
                        let _ = super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, skill));
                        return dodge(ctx, e, fx, true);
                    }
                    Some(true) => {}
                    // (m37 r7, class a) `stalling_roll_at_end_of_turn` is total.
                    None => {
                        debug_assert!(false, "stalling_roll_at_end_of_turn undecided");
                        return Flow::Unported;
                    }
                }
            }
        }
        match reroll::choice(pos, action::DODGE, canceled) {
            Choice::Unknown => {
                // (m37 r6, class a) A dodger off the playing team, as above.
                #[cfg(not(test))]
                debug_assert!(false, "MoveDodge: a dodger off the playing team");
                return Flow::Unported;
            }
            Choice::Asked(_) => {
                if due_to_diving_tackle {
                    e.p[RE_ROLL_USED] |= OFFERED;
                    fx.publish(ParamKey::ModifierChoiceOffered, 1);
                }
                e.p[ROLL] &= !ARM_BAR_WAIT;
                if D::RECORDS {
                    crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, slot);
                }
                return Flow::Continue;
            }
            Choice::None => {}
        }
    }
    if due_to_diving_tackle {
        succeed(e, fx)
    } else {
        failure(ctx, e, fx)
    }
}

/// `handle_status` for a failure: with the option `standFirmNoDropOnFailedDodge` the dodger
/// stays up and END_PLAYER_ACTION true is published (the next step); else the fall.
fn failure<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if ctx.pos.g.options & opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Next;
    }
    fail_dodge(ctx, e, fx)
}

/// `handle_status` for a success.
fn succeed(e: &Entry, fx: &mut Fx) -> Flow {
    let w = e.p[RE_ROLL_USED];
    let re_rolled = reroll::action_of(w, RR_SHIFT) == action::DODGE && reroll::source_of(w, RR_SHIFT) != source::NONE;
    fx.publish(ParamKey::ReRollUsed, (w & 1 != 0 || re_rolled) as i32);
    Flow::Next
}

/// `fail_dodge`, reached through `handle_status` ([`failure`]) or straight from a declined or
/// unusable re-roll (which falls whatever the option says).
/// (12-29) Whether a failed dodge can wait for the other coach's Arm Bar choice
/// ([`fail_dodge`]'s "several"): two or more opponents next to the square left that would be
/// candidates. Read before a re-roll (the wide debug self-play, chaos mirror seed 990665 and
/// chaos_ogre mirror seed 991027: an unrecorded source, then this wait after the re-roll's die).
fn arm_bar_wait_possible(pos: &Position, e: &Entry) -> bool {
    if e.p[ROLL] & (ARM_BAR_MASK | ARM_BAR_CHOICE) != 0 || e.p[FROM] == 0 || pos.acting.slot == NO_SLOT {
        return false;
    }
    let opp_home = !is_home_slot(pos.acting.slot);
    let mut n = 0;
    for c in word_sq(e.p[FROM]).neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT
            && is_home_slot(s) == opp_home
            && s != pos.g.thrower
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones() && st.is_able_to_move())
            && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE)
        {
            n += 1;
        }
    }
    n >= 2
}

fn fail_dodge<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    // `find_adjacent_opposing_players_with_property(game, acting, from, ARM_BAR, true)` less
    // the thrower: the opponents next to the square left who have tackle zones, are able to
    // move and add to the armour or injury roll. The player chosen comes first, then the one
    // there is; among several the other coach picks (the player choice; the step waits), and
    // a choice of nobody leaves none.
    let opp_home = !is_home_slot(pos.acting.slot);
    let chosen = (e.p[ROLL] & ARM_BAR_MASK) >> ARM_BAR_SHIFT;
    let choice = e.p[ROLL] & ARM_BAR_CHOICE != 0;
    let mut arm_bar = NO_SLOT;
    let mut several = false;
    // The engine step reads the square left only when it holds one.
    let from = if chosen != 0 || choice || e.p[FROM] == 0 { Coord::NONE } else { word_sq(e.p[FROM]) };
    if chosen != 0 {
        arm_bar = (chosen - 1) as Slot;
    }
    let around = if from.is_none() { [Coord::NONE; 8] } else { from.neighbours() };
    for c in around {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT
            && is_home_slot(s) == opp_home
            && s != pos.g.thrower
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones() && st.is_able_to_move())
            && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE)
        {
            several |= arm_bar != NO_SLOT;
            arm_bar = s;
        }
    }
    if several {
        e.p[ROLL] |= ARM_BAR_WAIT;
        // `DialogPlayerChoiceParameter(otherTeam, ARM_BAR, ..)`, the timer stopped.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, true);
        }
        return Flow::Continue;
    }
    let t = if arm_bar == NO_SLOT { fall::DODGE } else { fall::dodge_for_spp(arm_bar) };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Type(t).pack());
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => {
            e.p[GOTO_ON_FAILURE] = p.v as i16;
            e.phase |= BUILT;
        }
        ParamKey::CoordinateFrom | ParamKey::CoordinateTo => {
            e.p[if p.key == ParamKey::CoordinateFrom { FROM } else { TO }] = sq_word(Coord::unpack(p.v as i16));
        }
        ParamKey::DodgeRoll => e.p[ROLL] = (e.p[ROLL] & !ROLL_MASK) | (p.v as i16 & ROLL_MASK),
        ParamKey::UsingDivingTackle => {
            e.p[USING_DIVING_TACKLE] = (p.v != 0) as i16;
            e.phase |= DT_SET;
        }
        ParamKey::ReRollUsed => e.p[RE_ROLL_USED] = (e.p[RE_ROLL_USED] & !1) | (p.v != 0) as i16,
        ParamKey::ModifierChoiceOffered => {
            e.p[RE_ROLL_USED] = (e.p[RE_ROLL_USED] & !OFFERED) | if p.v != 0 { OFFERED } else { 0 };
        }
        // (m37 round 4, class a) Never true in the fast core: the engine's MoveDodge publishes
        // them true only after the answer that chooses modifier skills
        // (`ReRollModifierChoice`), which neither agent sends and the fast core has no action
        // for, and DivingTackle's USING_BREAK_TACKLE true comes from its Break Tackle re-check,
        // which the newest revision (OPTIONAL_DODGE_MODIFIERS, the flow this step follows)
        // skips. A debug assertion (off in the unit tests); the value is ignored.
        ParamKey::UsingBreakTackle | ParamKey::UsingModifyingSkill | ParamKey::SelectedDodgeModifierSkills => {
            #[cfg(not(test))]
            debug_assert!(p.v == 0, "MoveDodge: {:?} true", p.key);
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, PlayerAction, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::SkillSet;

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

    const FROM_SQ: Coord = Coord::new(5, 5);
    const TO_SQ: Coord = Coord::new(6, 5);

    /// A dodger (AG 3+) that stepped from (5,5) to (6,5).
    fn ctx(rolls: &'static [i32]) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(3, TO_SQ);
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.players[3].stats[stat::AG] = 3;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::DODGING, true);
        c
    }

    fn opponent(c: &mut Ctx<Fixed>, slot: u8, at: Coord, skill: Option<SkillId>) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(STANDING));
        if let Some(s) = skill {
            let mut skills = SkillSet::EMPTY;
            skills.insert(s);
            c.pos.players[slot as usize].set_skills(skills);
        }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::MoveDodge);
        let mut give = |key, v| assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        give(ParamKey::GotoLabelOnFailure, Label::STEADY_FOOTING as i32);
        give(ParamKey::CoordinateFrom, FROM_SQ.pack() as i32);
        give(ParamKey::CoordinateTo, TO_SQ.pack() as i32);
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        start(c, e, &mut fx)
    }

    #[test]
    fn not_dodging_draws_nothing() {
        let mut c = ctx(&[]);
        c.pos.acting.set_flag(ap::DODGING, false);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// `fail_dodge` (`failed_dodge_goes_to_failure_label`): the roll, the context of the
    /// DropDodge fall, the failure label; no END_TURN from this step.
    #[test]
    fn a_failed_dodge_without_a_re_roll_falls() {
        let used = |c: &mut Ctx<Fixed>| {
            c.pos.g.home_playing = true;
            c.pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
        };
        let mut c = ctx(&[2]);
        used(&mut c);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DodgeRoll, v: 2 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::ModifierChoiceOffered, v: 0 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::DODGE).pack() }));
        assert!(fx.published(3).is_none());
        // Arm Bar adds to the roll, the option keeps the dodger up.
        let mut c = ctx(&[2]);
        used(&mut c);
        // `fail_dodge_single_arm_bar_...` (step_move_dodge.rs): one arm bar player next to the
        // square left, with tackle zones and able to move, is the fall's arm bar player; one
        // who cannot move is none; two are the coach's choice.
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        assert!(c.pos.players[40].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::DODGE).pack() }));
        let mut c = ctx(&[2]);
        used(&mut c);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        c.pos.board.set_state(40, PState(STANDING | crate::pstate::BIT_ACTIVE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(
            fx.published(2),
            Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::dodge_for_spp(40)).pack() })
        );
        // The thrower is no arm bar player.
        let mut c = ctx(&[2]);
        used(&mut c);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        c.pos.board.set_state(40, PState(STANDING | crate::pstate::BIT_ACTIVE));
        c.pos.g.thrower = 40;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::DODGE).pack() }));
        let mut c = ctx(&[2]);
        used(&mut c);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        opponent(&mut c, 41, Coord::new(4, 4), Some(SkillId::ArmBar));
        c.pos.board.set_state(40, PState(STANDING | crate::pstate::BIT_ACTIVE));
        c.pos.board.set_state(41, PState(STANDING | crate::pstate::BIT_ACTIVE));
        // Two: the step waits for the other coach's choice (`fail_dodge`, the ARM_BAR dialog).
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        // ARM_BAR_WAIT is set at the wait (the ARM_BAR dialog); the choice clears it.
        assert_eq!((e.p[ROLL], state(&e)), (2 | ARM_BAR_WAIT, (0, action::DODGE, source::NONE)));
        // `handle_command_1121` SelectPlayer: the player named is the fall's arm bar player;
        // with DODGE as the re-rolled action the dodger falls on the die that lies.
        let waiting = (c.pos.clone(), e);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 41, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(e.p[ROLL], 2 | ARM_BAR_CHOICE | 42 << ARM_BAR_SHIFT);
        assert_eq!(
            fx.published(0),
            Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::dodge_for_spp(41)).pack() })
        );
        assert_eq!(c.dice.main_calls(), 1);
        // The empty answer: the choice is made, nobody is the arm bar player.
        c.pos = waiting.0;
        let mut e = waiting.1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(e.p[ROLL], 2 | ARM_BAR_CHOICE);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::DODGE).pack() }));
        assert_eq!(c.dice.main_calls(), 1);
        // A second answer is not the engine's path.
        assert_eq!(answer(&mut c, &mut e, act::SELECT_NONE).0, Flow::Unported);
    }

    /// engine: step_move_dodge.rs::stand_firm_no_drop_option_returns_next_step_on_failure
    /// engine: step_move_dodge.rs::stand_firm_no_drop_option_disabled_still_goes_to_failure_label
    /// (`handle_status` of a failure: with the option the dodger stays up and the action ends; a
    /// declined re-roll falls whatever the option says.)
    #[test]
    fn the_stand_firm_option_keeps_a_failed_dodger_up() {
        let used = |c: &mut Ctx<Fixed>| {
            c.pos.g.home_playing = true;
            c.pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
        };
        let mut c = ctx(&[2]);
        used(&mut c);
        c.pos.g.options |= opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        let mut published = Vec::new();
        let mut i = 0;
        while let Some(p) = fx.published(i) {
            published.push(p.key);
            i += 1;
        }
        assert_eq!(published.last(), Some(&ParamKey::EndPlayerAction));
        assert!(!published.contains(&ParamKey::SteadyFootingContext));
        let mut c = ctx(&[2]);
        used(&mut c);
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        let mut c = dodger_with(&[2], None, 2);
        c.pos.g.options |= opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
    }

    /// `execute_step_1121` after the arm bar answer when DODGE is not the re-rolled action (a
    /// re-roll was used before this dodge, so none was offered): Diving Tackle is undecided and
    /// no modifier choice was offered, so a fresh die is rolled; `offer_rescue` falls back at
    /// once when it fails too, with the player chosen.
    #[test]
    fn the_arm_bar_answer_without_a_re_rolled_action_rolls_a_fresh_die() {
        for (second, flow) in [(6, Flow::Next), (1, Flow::Goto(Label::STEADY_FOOTING))] {
            let rolls: &'static [i32] = if second == 6 { &[2, 6] } else { &[2, 1] };
            let mut c = ctx(rolls);
            opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
            opponent(&mut c, 41, Coord::new(4, 4), Some(SkillId::ArmBar));
            c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
            c.pos.board.set_state(41, PState(STANDING | BIT_ACTIVE));
            let mut e = entry();
            set_param(&mut e, &Param { key: ParamKey::ReRollUsed, v: 1 });
            assert_eq!(run(&mut c, &mut e), Flow::Continue);
            assert_eq!((e.p[ROLL], state(&e)), (2 | ARM_BAR_WAIT, (1, action::NONE, source::NONE)));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 40, 0), &mut fx), flow);
            assert_eq!(c.dice.main_calls(), 2);
            assert_eq!(e.p[ROLL] & ROLL_MASK, second as i16);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::DodgeRoll, v: second }));
            if second == 1 {
                assert_eq!(
                    fx.published(2),
                    Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::dodge_for_spp(40)).pack() })
                );
            } else {
                assert_eq!(fx.published(2), Some(Param { key: ParamKey::ReRollUsed, v: 1 }));
            }
        }
    }

    #[test]
    fn a_dodge_into_the_open_needs_the_agility() {
        let mut c = ctx(&[3]);
        opponent(&mut c, 40, Coord::new(4, 5), None);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[ROLL], 3);
        let mut c = ctx(&[2]);
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// ARM_BAR_WAIT: not set at the re-roll offer; set when the declined offer leads to the
    /// Arm Bar choice of two players; cleared by the choice, and by a re-roll offer shown again.
    #[test]
    fn the_arm_bar_wait_bit_is_set_and_cleared() {
        let two = || {
            let mut c = dodger_with(&[2], None, 2);
            opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
            opponent(&mut c, 41, Coord::new(4, 4), Some(SkillId::ArmBar));
            c.pos.board.set_state(40, PState(STANDING | crate::pstate::BIT_ACTIVE));
            c.pos.board.set_state(41, PState(STANDING | crate::pstate::BIT_ACTIVE));
            c
        };
        let mut c = two();
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, 0);
        // The offer shown with the bit set clears it.
        let mut c2 = two();
        let mut e2 = entry();
        e2.p[ROLL] |= ARM_BAR_WAIT;
        assert_eq!(run(&mut c2, &mut e2), Flow::Continue);
        assert_eq!(e2.p[ROLL] & ARM_BAR_WAIT, 0);
        // The decline: the Arm Bar choice waits.
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Continue);
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, ARM_BAR_WAIT);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 40, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(e.p[ROLL] & ARM_BAR_WAIT, 0);
    }

    fn dodger_with(rolls: &'static [i32], skill: Option<SkillId>, rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = ctx(rolls);
        c.pos.turn[0].rerolls = rerolls;
        if let Some(skill) = skill {
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[3].set_skills(skills);
        }
        c
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, kind: u8) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(kind, 0, 0), &mut fx);
        (flow, fx)
    }

    fn state(e: &Entry) -> (i16, i16, i16) {
        let w = e.p[RE_ROLL_USED];
        (w & 1, reroll::action_of(w, RR_SHIFT), reroll::source_of(w, RR_SHIFT))
    }

    /// `the_dodge_skill_re_rolls_a_failed_dodge_under_1121`: the Dodge skill re-rolls at once,
    /// with no prompt and no team re-roll; a second failure falls.
    #[test]
    fn the_dodge_skill_re_rolls_without_asking() {
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 2);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::DODGE));
        assert_eq!((e.p[ROLL], c.dice.main_calls(), c.pos.turn[0].rerolls), (3, 2, 2));
        assert!(c.pos.acting.used_skills.has(SkillId::Dodge) && c.pos.used[3].has(SkillId::Dodge));
        // Both rolls are published, then RE_ROLL_USED true.
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DodgeRoll, v: 2 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::DodgeRoll, v: 3 }));
        assert_eq!(fx.published(4), Some(Param { key: ParamKey::ReRollUsed, v: 1 }));
        let mut c = dodger_with(&[2, 2], Some(SkillId::Dodge), 2);
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 2));
    }

    /// `a_tackler_next_to_the_dodger_cancels_the_dodge_re_roll_under_1121`: Tackle next to the
    /// square left cancels the skill; the dialog then offers the team re-roll, or nothing.
    #[test]
    fn tackle_cancels_the_dodge_skill() {
        let mut c = dodger_with(&[2], Some(SkillId::Dodge), 0);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::Tackle));
        assert!(c.pos.players[40].has_prop(prop::CANCELS_CAN_REROLL_DODGE));
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        assert!(!c.pos.used[3].has(SkillId::Dodge));
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 1);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::Tackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(state(&e), (0, action::DODGE, source::NONE));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::TEAM));
        assert_eq!(c.pos.turn[0].rerolls, 0);
        assert!(!c.pos.used[3].has(SkillId::Dodge));
        // A tackler without tackle zones cancels nothing.
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::Tackle));
        c.pos.board.set_state(40, PState(crate::pstate::PRONE));
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
    }

    /// Outside the turn modes that let Dodge re-roll on its own, the dialog offers it; the bare
    /// accept is the skill, as the dialog lists no team re-roll beside an every-turn skill.
    #[test]
    fn the_dodge_skill_is_offered_where_it_does_not_re_roll_on_its_own() {
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 2);
        c.pos.g.turn_mode = TurnMode::KickoffReturn;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(state(&e), (0, action::DODGE, source::NONE));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::DODGE));
        assert_eq!(c.pos.turn[0].rerolls, 2);
        assert!(c.pos.used[3].has(SkillId::Dodge));
    }

    /// The team re-roll: offered with the failed roll kept and no source yet; accepted it is
    /// spent and the dodge rolled again (a second failure falls); declined the dodger falls.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let mut c = dodger_with(&[2, 4], None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!((e.p[ROLL], state(&e)), (2, (0, action::DODGE, source::NONE)));
        let (flow, fx) = answer(&mut c, &mut e, act::USE_RE_ROLL);
        assert_eq!(flow, Flow::Next);
        assert_eq!((e.p[ROLL], c.dice.main_calls(), c.pos.turn[0].rerolls), (4, 2, 1));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DodgeRoll, v: 4 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::ModifierChoiceOffered, v: 0 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::ReRollUsed, v: 1 }));
        let mut c = dodger_with(&[2, 2], None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        let mut c = dodger_with(&[2], None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let (flow, fx) = answer(&mut c, &mut e, act::DECLINE_RE_ROLL);
        assert_eq!(flow, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::DODGE).pack() }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        // A Loner who fails his roll falls with the re-roll spent and no second dodge roll.
        let mut c = dodger_with(&[2, 3], Some(SkillId::Loner), 2);
        c.pos.players[3].loner = 4;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        // Another command, or a command at a step that did not ask, is not handled.
        let mut c = dodger_with(&[2], None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::END_TURN).0, Flow::Unported);
        assert_eq!(answer(&mut c, &mut entry(), act::USE_RE_ROLL).0, Flow::Unported);
        // A move command (the last arm of `handle_command_1121`): nothing changes, the step
        // waits on, and the dialog's answer still works.
        let mut c = dodger_with(&[2, 5], None, 2);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let waiting = e;
        assert_eq!(answer(&mut c, &mut e, act::MOVE).0, Flow::Continue);
        assert_eq!((e.p, e.phase, c.dice.main_calls()), (waiting.p, waiting.phase, 1));
        // So too with the DODGING flag off (the engine's last arm reads no state).
        c.pos.acting.flags &= !ap::DODGING;
        assert_eq!(answer(&mut c, &mut e, act::MOVE).0, Flow::Continue);
        assert_eq!(e.p, waiting.p);
        c.pos.acting.flags |= ap::DODGING;
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
    }

    /// `would_end_of_turn_trigger_stalling_roll`: a team-mate with the ball who is still active
    /// may be stalling (the route search): the Dodge skill is then not used on its own.
    #[test]
    fn a_possible_stalling_roll_keeps_the_dodge_skill_from_re_rolling_on_its_own() {
        let carrier = |c: &mut Ctx<Fixed>| {
            c.pos.board.set_coord(5, Coord::new(20, 10));
            c.pos.board.set_state(5, PState(STANDING | BIT_ACTIVE));
            c.pos.players[5].stats[stat::MA] = 6;
            c.pos.g.ball = Coord::new(20, 10);
            c.pos.g.ball_in_play = true;
            c.pos.g.ball_moving = false;
            c.pos.turn[0].turn_nr = 3;
            c.pos.g.options |= opt::ENABLE_STALLING_CHECK;
        };
        // `offer_rescue`: the stalling roll at stake, the re-roll dialog lists the Dodge skill
        // (`ask_for_rescue` with the uncanceled skill); the bare accept uses it.
        let mut c = dodger_with(&[2, 6], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        assert_eq!(stalling_roll_at_end_of_turn(&c.pos, 3), Some(true));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let w = e.p[RE_ROLL_USED];
        assert_eq!((w & 1, reroll::action_of(w, RR_SHIFT), reroll::source_of(w, RR_SHIFT), c.dice.main_calls()), (0, action::DODGE, source::NONE, 1));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        let w = e.p[RE_ROLL_USED];
        assert_eq!((w & 1, reroll::source_of(w, RR_SHIFT), c.dice.main_calls()), (1, source::DODGE, 2));
        // Out of reach of the end zone the carrier is not stalling.
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        c.pos.players[5].stats[stat::MA] = 4;
        assert_eq!(stalling_roll_at_end_of_turn(&c.pos, 3), Some(false));
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        // After turn 6, without the option, or with the carrier done: no stalling roll.
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        c.pos.turn[0].turn_nr = 7;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        c.pos.g.options &= !opt::ENABLE_STALLING_CHECK;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        c.pos.board.set_state(5, PState(STANDING));
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        // The dodger himself with the ball is excluded.
        let mut c = dodger_with(&[2, 3], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        c.pos.board.set_coord(5, Coord::NONE);
        c.pos.g.ball = TO_SQ;
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
    }

    #[test]
    fn tackle_zones_on_the_target_square_count() {
        // one opponent next to (6,5): 4+
        let mut c = ctx(&[3]);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 1);
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        let mut c = ctx(&[4]);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        // `is_affected_by_tackle_zones`: a Stunty dodger counts none of them, but still the
        // opponent who makes dodging harder.
        let mut c = ctx(&[3]);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        opponent(&mut c, 41, Coord::new(7, 6), None);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Stunty);
        c.pos.players[3].set_skills(skills);
        assert!(c.pos.players[3].has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING));
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 0);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        opponent(&mut c, 42, Coord::new(4, 5), Some(SkillId::PrehensileTail));
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 1);
    }

    #[test]
    fn a_six_always_succeeds_and_a_one_always_fails() {
        let mut c = ctx(&[6]);
        for (i, at) in [Coord::new(7, 4), Coord::new(7, 5), Coord::new(7, 6), Coord::new(6, 6)].into_iter().enumerate() {
            opponent(&mut c, 40 + i as u8, at, None);
        }
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 4);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        let mut c = ctx(&[1]);
        c.pos.players[3].stats[stat::AG] = 1;
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
    }

    #[test]
    fn skills_change_the_sum() {
        let mut c = ctx(&[]);
        opponent(&mut c, 40, Coord::new(4, 4), Some(SkillId::PrehensileTail));
        opponent(&mut c, 41, Coord::new(4, 6), Some(SkillId::PrehensileTail));
        // two tails next to the square left: 1, whatever the count
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 1);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::TwoHeads);
        skills.insert(SkillId::Titchy);
        c.pos.players[3].set_skills(skills);
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), -1);
    }

    /// `diving_tackle_look_ahead` (`diving_tackle_look_ahead_offers_the_re_roll_and_a_decline_
    /// keeps_the_success`, `a_failed_loner_roll_on_the_diving_tackle_re_roll_keeps_the_dodge_
    /// from_the_switch_on`): a success Diving Tackle could flip offers the re-roll, with the
    /// modifier choice marked offered and no re-rolled action; a decline keeps the success.
    #[test]
    fn a_diving_tackler_that_could_flip_the_roll_offers_the_re_roll() {
        // AG 3, roll 4: with Diving Tackle 5+ would fail. Nothing to re-roll with: the success.
        let mut c = ctx(&[4]);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[RE_ROLL_USED], 0);
        // roll 5 holds against the +2
        let mut c = dodger_with(&[5], None, 2);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        // With a team re-roll the dialog comes; declined, the die stands and nothing is rolled.
        let mut c = dodger_with(&[4], None, 2);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[RE_ROLL_USED], OFFERED);
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::ModifierChoiceOffered, v: 1 }));
        let (flow, fx) = answer(&mut c, &mut e, act::DECLINE_RE_ROLL);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::ReRollUsed, v: 0 }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        // Accepted, the team re-roll is spent and the dodge rolled again; the new die is open
        // to the same threat, with no re-roll left to answer it.
        let mut c = dodger_with(&[4, 4], None, 2);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let (flow, fx) = answer(&mut c, &mut e, act::USE_RE_ROLL);
        assert_eq!(flow, Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::TEAM));
        assert_eq!(e.p[RE_ROLL_USED] & OFFERED, 0);
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::ModifierChoiceOffered, v: 0 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::ReRollUsed, v: 1 }));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        // The re-rolled die fails: the fall.
        let mut c = dodger_with(&[4, 2], None, 2);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        // A Loner who fails his roll keeps the die that was rolled: the success.
        let mut c = dodger_with(&[4, 3], Some(SkillId::Loner), 2);
        c.pos.players[3].loner = 4;
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        let (flow, fx) = answer(&mut c, &mut e, act::USE_RE_ROLL);
        assert_eq!(flow, Flow::Next);
        assert_eq!(state(&e), (0, action::DODGE, source::NONE));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::ReRollUsed, v: 0 }));
        assert_eq!((e.p[ROLL], c.dice.main_calls(), c.pos.turn[0].rerolls), (4, 2, 1));
        // The Dodge skill is not used on its own against the threat: it is offered.
        let mut c = dodger_with(&[4, 5], Some(SkillId::Dodge), 0);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!((c.dice.main_calls(), e.p[RE_ROLL_USED]), (1, OFFERED));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::DODGE));
        assert!(c.pos.used[3].has(SkillId::Dodge));
    }

    /// The step run again for the kept die with the modifier choice offered (the parameters of
    /// the first run): nothing is rolled or offered again; the die is evaluated as it lies.
    #[test]
    fn an_offered_choice_is_not_offered_again_for_the_kept_die() {
        let mut c = dodger_with(&[], None, 2);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DodgeRoll, v: 4 });
        set_param(&mut e, &Param { key: ParamKey::ModifierChoiceOffered, v: 1 });
        // Diving Tackle not decided: the success stands.
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        // Declared: the die fails, and no rescue is offered a second time.
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// step_move_dodge.rs `handle_command_1121` (`re_roll_source = command_re_roll_source or
    /// the bare accept's`): what the step records for each named source.
    #[test]
    fn the_recorded_source_is_the_commands() {
        use reroll::named;
        assert_eq!(recorded_source(named::NONE, source::DODGE), Some(source::DODGE));
        assert_eq!(recorded_source(named::TEAM_RE_ROLL, source::DODGE), Some(source::TEAM));
        assert_eq!(recorded_source(named::DRIVE_BONUS, source::TEAM), Some(SRC_DRIVE_BONUS));
        assert_eq!(recorded_source(named::skill(SkillId::Dodge), source::TEAM), Some(source::DODGE));
        assert_eq!(recorded_source(named::skill(SkillId::SureFeet), source::TEAM), Some(source::SURE_FEET));
        assert_eq!(recorded_source(named::TEAM_MASCOT, source::TEAM), Some(SRC_TEAM_MASCOT));
        assert_eq!(SOURCE_NAMES[SRC_TEAM_MASCOT as usize - 1], "Team Mascot");
        // (m37 r15) Pro alone and Pro with the team re-roll, as `reroll::COMPOSED_NAMES` names them.
        assert_eq!(recorded_source(named::PRO_ALONE, source::TEAM), Some(SRC_PRO));
        assert_eq!(recorded_source(named::PRO_ALONE | named::PART_TEAM, source::TEAM), Some(SRC_PRO_TRR));
        assert_eq!(reroll::composed_of("Pro"), Some(named::PRO_ALONE));
        assert_eq!(reroll::composed_of("Pro TRR"), Some(named::PRO_ALONE | named::PART_TEAM));
        assert_eq!((SOURCE_NAMES[SRC_PRO as usize - 1], SOURCE_NAMES[SRC_PRO_TRR as usize - 1]), ("Pro", "Pro TRR"));
        for n in [
            named::NO_SOURCE,
            named::TEAM_MASCOT | named::PART_TEAM,
            named::skill(SkillId::MesmerisingDance),
            named::skill(SkillId::TheBallista),
            named::skill(SkillId::SureHands),
            named::skill(SkillId::Pass),
            named::skill(SkillId::Block),
        ] {
            assert_eq!(recorded_source(n, source::TEAM), None, "{n:#x}");
        }
        // Such a name is recorded only when the step waits again: an accept naming a source
        // that spends nothing (`use_named`: false) fails the dodge, natively.
        for n in [named::TEAM_MASCOT, named::NO_SOURCE] {
            let mut c = dodger_with(&[1], None, 1);
            let mut e = entry();
            assert_eq!(run(&mut c, &mut e), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            let flow = crate::steps::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, n as i16, 0), &mut fx);
            assert!(flow != Flow::Unported && flow != Flow::Continue, "{n:#x} {flow:?}");
            assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 1));
        }
    }

    /// step_move_dodge.rs `handle_command_1121` (StepMoveDodge.java `handleCommand`): the re-roll
    /// accept names Break Tackle, a skill that is not a re-roll source, so the step keeps that
    /// name as its source. Then the re-rolled die fails and Break Tackle's modifier choice brings
    /// the dialog again. The payload does not hold the name, so the answer is unported, and
    /// (m37 bias self-play, dwarf v human seed 970370) it is refused before any die whenever
    /// such a wait can come: the legal lists' trials refuse it at the decision. A dodger without
    /// a modifier skill takes the same answer natively.
    #[test]
    fn a_re_roll_named_by_a_modifier_skill_is_refused_before_the_die() {
        use reroll::named;
        let n = named::skill(SkillId::BreakTackle);
        assert_eq!(recorded_source(n, source::TEAM), None);
        // AG 3 into two tackle zones needs 5+: the 2 fails with no option (Break Tackle at ST 3
        // makes it 4+), and the team re-roll is offered.
        let mut c = break_tackler(&[2, 4], 3, 1);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(state(&e), (0, action::DODGE, source::NONE));
        assert!(modifier_option_possible(&c.pos));
        let mut fx = Box::new(Fx::new());
        let flow = crate::steps::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, n as i16, 0), &mut fx);
        assert_eq!((flow, c.dice.main_calls(), c.pos.turn[0].rerolls), (Flow::Unported, 1, 1));
        // Break Tackle used this activation: no wait can come, and the answer is played.
        let mut c = break_tackler(&[2, 4], 3, 1);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        c.pos.acting.used_skills.insert(SkillId::BreakTackle);
        assert!(!modifier_option_possible(&c.pos));
        let mut fx = Box::new(Fx::new());
        let flow = crate::steps::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, n as i16, 0), &mut fx);
        assert!(flow != Flow::Unported && flow != Flow::Continue, "{flow:?}");
        // A dodger without Break Tackle naming it: the same, natively.
        let mut c = dodger_with(&[2, 4], None, 1);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert!(!modifier_option_possible(&c.pos));
        let mut fx = Box::new(Fx::new());
        let flow = crate::steps::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, n as i16, 0), &mut fx);
        assert!(flow != Flow::Unported && flow != Flow::Continue, "{flow:?}");
    }

    fn break_tackler(rolls: &'static [i32], st: i8, rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = dodger_with(rolls, Some(SkillId::BreakTackle), rerolls);
        c.pos.players[3].stats[stat::ST] = st;
        opponent(&mut c, 40, Coord::new(7, 5), None);
        opponent(&mut c, 41, Coord::new(7, 6), None);
        c
    }

    /// `break_tackle_is_an_option_of_the_rescue_dialog_at_1121`,
    /// `break_tackle_that_cannot_save_the_dodge_reports_would_not_help`: AG 3 into two tackle
    /// zones needs 5+; Break Tackle would make it 4+ (ST 3), 3+ (ST 4), 2+ (ST 5).
    #[test]
    fn break_tackle_raises_the_modifier_choice_when_it_would_save_the_roll() {
        for (st, roll, option) in [(3, 4, true), (3, 3, false), (4, 3, true), (4, 2, false), (5, 2, true), (5, 1, false)] {
            let rolls: &'static [i32] = Box::leak(Box::new([roll]));
            // No re-roll: the dialog comes for the option alone, or the dodger falls.
            let mut c = break_tackler(rolls, st, 0);
            let mut e = entry();
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut e, &mut fx);
            if !option {
                assert_eq!(flow, Flow::Goto(Label::STEADY_FOOTING), "ST {st} roll {roll}");
                continue;
            }
            assert_eq!(flow, Flow::Continue, "ST {st} roll {roll}");
            assert_eq!((state(&e), e.p[RE_ROLL_USED] & OFFERED), ((0, action::DODGE, source::NONE), OFFERED));
            assert_eq!(fx.published(2), Some(Param { key: ParamKey::ModifierChoiceOffered, v: 1 }));
            // The bare accept of a dialog that lists no re-roll is "TRR" (`handle_command_1121`),
            // which finds none: the die is evaluated as it lies and fails, no die drawn. The
            // decline falls with the skill unused.
            let mut bare = e.clone();
            assert_eq!(answer(&mut c, &mut bare, act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
            assert_eq!((state(&bare), c.dice.main_calls()), ((0, action::DODGE, source::NONE), 1));
            assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
            assert!(!c.pos.used[3].has(SkillId::BreakTackle));
            assert_eq!(c.dice.main_calls(), 1);
        }
        // A used Break Tackle is no option.
        let mut c = break_tackler(&[4], 3, 0);
        c.pos.used[3].insert(SkillId::BreakTackle);
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        // With a team re-roll the same dialog offers it: accepted, the new die may raise the
        // choice again, now with no re-roll to list.
        let mut c = break_tackler(&[4, 4], 3, 1);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Continue);
        assert_eq!((state(&e), e.p[RE_ROLL_USED] & OFFERED), ((1, action::DODGE, source::TEAM), OFFERED));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        // The second dialog allows no re-roll: a bare accept is "TRR", which finds none (the
        // die lies and fails); a named "Drive Bonus ReRoll" is recorded under its own name and
        // spends the drive bonus re-roll: a fresh die (a 6, the success).
        assert_eq!(answer(&mut c, &mut e.clone(), act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        let mut drive = break_tackler(&[4, 4, 6], 3, 1);
        let mut de = entry();
        assert_eq!(run(&mut drive, &mut de), Flow::Continue);
        assert_eq!(answer(&mut drive, &mut de, act::USE_RE_ROLL).0, Flow::Continue);
        drive.pos.turn[0].rerolls = 1;
        drive.pos.turn[0].rerolls_pump_up_the_crowd_one_drive = 1;
        let mut fx = Box::new(Fx::new());
        let named = Action::new(act::USE_RE_ROLL, reroll::named::DRIVE_BONUS as i16, 0);
        assert_eq!(crate::steps::command(&mut drive, &mut de, &named, &mut fx), Flow::Next);
        assert_eq!((reroll::source_of(de.p[RE_ROLL_USED], RR_SHIFT), drive.dice.main_calls()), (SRC_DRIVE_BONUS, 3));
        assert_eq!((drive.pos.turn[0].rerolls, drive.pos.turn[0].rerolls_pump_up_the_crowd_one_drive), (0, 0));
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 2);
        // A Loner who fails the re-roll roll keeps the die: it fails as it lies, the choice
        // being offered already.
        let mut c = break_tackler(&[4, 3], 3, 1);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BreakTackle);
        skills.insert(SkillId::Loner);
        c.pos.players[3].set_skills(skills);
        c.pos.players[3].loner = 4;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 0));
        // A Diving Tackle that could still come counts against the option: 5+2 = 7+, less 1.
        let mut c = break_tackler(&[5], 3, 0);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        let mut c = break_tackler(&[4], 3, 0);
        opponent(&mut c, 42, Coord::new(4, 5), Some(SkillId::DivingTackle));
        assert_eq!(run(&mut c, &mut entry()), Flow::Goto(Label::STEADY_FOOTING));
        // A success the tackler could flip, which Break Tackle would hold: the choice (ST 5:
        // 5+2-3 = 4+), with no re-rolled action.
        let mut c = break_tackler(&[5], 5, 0);
        opponent(&mut c, 42, Coord::new(4, 5), Some(SkillId::DivingTackle));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[RE_ROLL_USED], OFFERED);
        assert_eq!(answer(&mut c, &mut e, act::DECLINE_RE_ROLL).0, Flow::Next);
    }

    /// `swift_as_the_breeze_is_offered_before_the_dodge_reroll_and_passes_the_dodge`: the skill
    /// that ignores the modifiers is an option when the die beats the bare agility; the Dodge
    /// skill is then offered in the dialog and not used on its own.
    #[test]
    fn the_modifier_ignoring_skill_raises_the_choice_before_the_dodge_skill_re_rolls() {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SwiftAsTheBreeze);
        skills.insert(SkillId::Dodge);
        let mut c = dodger_with(&[3, 6], None, 0);
        c.pos.players[3].set_skills(skills);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert!(c.pos.players[3].has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!((c.dice.main_calls(), state(&e), e.p[RE_ROLL_USED] & OFFERED), (1, (0, action::DODGE, source::NONE), OFFERED));
        assert!(!c.pos.used[3].has(SkillId::Dodge));
        assert_eq!(answer(&mut c, &mut e, act::USE_RE_ROLL).0, Flow::Next);
        assert_eq!(state(&e), (1, action::DODGE, source::DODGE));
        // A die below the agility is none: the Dodge skill re-rolls at once.
        let mut c = dodger_with(&[2, 4], None, 0);
        c.pos.players[3].set_skills(skills);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// engine: step_move_dodge.rs::break_tackle_not_needed_is_not_consumed: a roll that
    /// succeeds without Break Tackle leaves the skill unused and asks nothing.
    #[test]
    fn break_tackle_not_needed_is_not_consumed() {
        let mut c = break_tackler(&[6], 5, 0);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(e.p[RE_ROLL_USED], 0);
        assert!(!c.pos.used[3].has(SkillId::BreakTackle) && !c.pos.acting.used_skills.has(SkillId::BreakTackle));
    }

    /// engine: step_move_dodge.rs::success_publishes_re_roll_used_false: a plain success
    /// publishes RE_ROLL_USED false after the roll.
    #[test]
    fn a_success_publishes_re_roll_used_false() {
        let mut c = ctx(&[3]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DodgeRoll, v: 3 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::ReRollUsed, v: 0 }));
        assert!(fx.published(3).is_none());
    }

    /// engine: step_move_dodge.rs::the_arm_bar_answer_fails_the_dodge_from_the_switch_on (the
    /// fixed half): the arm bar answer after a team-re-rolled, failed dodge spends no second
    /// re-roll, rolls no die and goes to the failure label.
    #[test]
    fn the_arm_bar_answer_after_a_re_rolled_dodge_falls() {
        let mut c = dodger_with(&[], None, 1);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DodgeRoll, v: 1 });
        reroll::set_action(&mut e.p[RE_ROLL_USED], RR_SHIFT, action::DODGE);
        reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, source::TEAM);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 40, 0), &mut fx), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.main_calls()), (1, 0));
        assert_eq!(
            fx.published(0),
            Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Type(fall::dodge_for_spp(40)).pack() })
        );
    }

    #[test]
    fn the_retry_keeps_the_die_and_adds_two() {
        let mut c = ctx(&[]);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DodgeRoll, v: 5 });
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 1 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        // Decided, the kept die that fails falls: no re-roll is offered, whatever the bank.
        e.p[ROLL] = 4;
        c.pos.turn[0].rerolls = 2;
        assert_eq!(run(&mut c, &mut e), Flow::Goto(Label::STEADY_FOOTING));
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn a_decided_false_evaluates_the_kept_die() {
        let mut c = ctx(&[]);
        let mut e = entry();
        set_param(&mut e, &Param { key: ParamKey::DodgeRoll, v: 3 });
        set_param(&mut e, &Param { key: ParamKey::UsingDivingTackle, v: 0 });
        assert_eq!(run(&mut c, &mut e), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    #[test]
    fn a_loaded_entry_without_a_decision_rolls_like_a_built_one() {
        // The engine writes `usingDivingTackle` only when it holds a value, so an entry loaded
        // without it is undecided, as a built one is.
        assert!(FIELDS.iter().any(|f| f.json == "usingDivingTackle" && f.phase == DT_SET));
        let mut built = entry();
        let mut loaded = built;
        loaded.phase = 0;
        let mut c = ctx(&[6]);
        let flow = run(&mut c, &mut built);
        let mut d = ctx(&[6]);
        assert_eq!(run(&mut d, &mut loaded), flow);
        assert_eq!((c.dice.main_calls(), d.dice.main_calls()), (1, 1));
        assert_eq!(built.p, loaded.p);
    }

    #[test]
    fn parameters_the_payload_does_not_hold_change_nothing() {
        let mut e = entry();
        // (class a) True cannot come; either value is ignored.
        for key in [ParamKey::UsingBreakTackle, ParamKey::UsingModifyingSkill, ParamKey::SelectedDodgeModifierSkills] {
            let before = e;
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), Recv::Pass);
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(e, before);
        }
        // MODIFIER_CHOICE_OFFERED is held, beside the re-roll state of its word.
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ModifierChoiceOffered, v: 1 }), Recv::Pass);
        assert_eq!(e.p[RE_ROLL_USED], OFFERED);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ModifierChoiceOffered, v: 0 }), Recv::Pass);
        assert_eq!(e.p[RE_ROLL_USED], 0);
        // Square (0, 0) is a square, and no square is none.
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: 0 }), Recv::Pass);
        assert_eq!((e.p[FROM], word_sq(e.p[FROM])), (1, Coord::new(0, 0)));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::NONE.pack() as i32 }), Recv::Pass);
        assert_eq!(e.p[FROM], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: FROM_SQ.pack() as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ReRollUsed, v: 1 }), Recv::Pass);
        assert_eq!(e.p[RE_ROLL_USED], 1);
    }
}
