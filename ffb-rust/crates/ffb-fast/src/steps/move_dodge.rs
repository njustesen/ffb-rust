//! bb2025 `StepMoveDodge`: `ffb-engine/src/step/bb2025/move_/step_move_dodge.rs`, the flow of
//! the newest revision (`execute_step_1121`, `dodge_1121`, `diving_tackle_look_ahead`,
//! `handle_status`), with the modifiers of
//! `ffb-engine/src/util/dodge_modifier_selection_service.rs` for no selected skill.
//!
//! Ported: no dodge; a dodge roll that succeeds and that no eligible Diving Tackle could turn
//! into a failure; the second evaluation of the kept die after Diving Tackle was decided, when
//! it still succeeds.
//!
//! A failed roll (`offer_rescue`, with `reroll.rs`), in the engine's order, while no re-roll was
//! used for this dodge and Diving Tackle is not decided yet:
//!
//! 1. the re-rolled action becomes DODGE;
//! 2. an unused Dodge skill in a REGULAR, BLITZ or pass-block turn mode, with no opposing
//!    player with tackle zones next to the square left who cancels it (Tackle), is used without
//!    asking when ending the turn now would not make a team-mate roll for stalling: re-roll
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
//! Unported: a failed roll of a player with Break Tackle or a skill that ignores the dodge
//! modifiers after the roll (the modifier choice), a fall with the option
//! `standFirmNoDropOnFailedDodge` on or with several opposing arm bar players next to the
//! square left (one is the arm bar player of the fall, "DropDodgeForSpp"), a possible stalling roll at step 2 (the route search), a dialog or a bare accept that
//! `reroll::choice` does not decide (Pro, a single-die skill), a command other than the two
//! answers, a success that Diving Tackle could flip (the rescue offer), and no acting
//! player.
//!
//! Payload: the failure label, from, to (`Coord::pack`, 0 = none), the dodge roll, using
//! diving tackle (1 = `Some(true)`), re-roll used (bit 0 of its word, the re-roll state above
//! it, [`RR_SHIFT`]). `Entry::phase`: [`BUILT`] when a sequence gave the failure label
//! (nothing reads it), [`DT_SET`] when `using_diving_tackle` is `Some(..)` (USING_DIVING_TACKLE
//! arrived; the engine writes the JSON key only then, so it loads from JSON too).
//! Not held: break tackle, the modifying and modifier-ignoring skills, the selected modifier
//! skills, the offered modifier choice, the arm bar.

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
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const FROM: usize = 1;
pub const TO: usize = 2;
pub const ROLL: usize = 3;
pub const USING_DIVING_TACKLE: usize = 4;
/// Bit 0: re-roll used. From [`RR_SHIFT`]: the re-roll state (`reroll` payload convention).
pub const RE_ROLL_USED: usize = 5;
pub const RR_SHIFT: u8 = 1;

pub const BUILT: u8 = 1;
pub const DT_SET: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0),
    Field::new("coordinateTo", TO, FieldKind::Coord, 0),
    Field::new("dodgeRoll", ROLL, FieldKind::Int, 0),
    // The engine writes the key only while it holds a value: `DT_SET` loads with it.
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE).written(DT_SET),
    Field::bit("reRollUsed", RE_ROLL_USED, 0),
    reroll::action_field(RE_ROLL_USED, RR_SHIFT),
    reroll::source_field(RE_ROLL_USED, RR_SHIFT),
];
pub const UNSET: &[&str] = &[
    "playerIdSingleUseReRoll",
    "usingBreakTackle",
    "usingModifyingSkill",
    "usingModifierIgnoringSkill",
    "rollModifiers",
    "armBarPlayerId",
    "armBarChoice",
    "dtRerollAsked",
    "selectedDodgeModifierSkills",
    "modifierChoiceOffered",
];

/// The key of [`UNSET`] that may be set all the same: `rollModifiers`, the names of the
/// modifiers of the last evaluation. The engine step writes them (they are set while it waits
/// for a re-roll answer) and never reads them.
pub const WRITTEN_ONLY: &[&str] = &["rollModifiers"];

/// A coordinate parameter as a payload word (0 = none); `None` for square (0, 0), which packs
/// to the same word.
fn coord_word(v: i32) -> Option<i16> {
    let c = Coord::unpack(v as i16);
    if c.is_none() {
        Some(0)
    } else if c.pack() == 0 {
        None
    } else {
        Some(c.pack())
    }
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
    // `using_diving_tackle`: decided (true / false) or not yet. Undecided, the die is rolled.
    let decided = e.p[USING_DIVING_TACKLE] != 0 || e.phase & DT_SET != 0;
    dodge(ctx, e, fx, !decided)
}

/// `handle_command_1121`, the two answers to the re-roll dialog, then `execute_step_1121`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    // The dialog this step raises comes with DODGE as the re-rolled action, no source yet, no
    // re-roll used and Diving Tackle undecided.
    let w = e.p[RE_ROLL_USED];
    if slot == NO_SLOT
        || !ctx.pos.acting.flag(ap::DODGING)
        || reroll::action_of(w, RR_SHIFT) != action::DODGE
        || reroll::source_of(w, RR_SHIFT) != source::NONE
        || w & 1 != 0
        || e.p[USING_DIVING_TACKLE] != 0
        || e.phase & DT_SET != 0
    {
        return Flow::Unported;
    }
    match a.kind {
        act::DECLINE_RE_ROLL => return fail_dodge(ctx, e, fx),
        act::USE_RE_ROLL => {}
        _ => return Flow::Unported,
    }
    // The bare accept: the offered team re-roll, else the offered re-roll skill. The dialog is
    // the one `offer_rescue` raised from this position.
    let from = Coord::unpack(e.p[FROM]);
    let src = match reroll::choice(&ctx.pos, action::DODGE, dodge_skill_canceled(&ctx.pos, from)) {
        Choice::Asked(Bare::Team) => source::TEAM,
        Choice::Asked(Bare::Skill(skill)) => reroll::source_of_skill(skill),
        _ => return Flow::Unported,
    };
    reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, src);
    match reroll::use_source(&mut ctx.pos, &mut ctx.dice, src) {
        None => return Flow::Unported,
        Some(false) => return fail_dodge(ctx, e, fx),
        Some(true) => e.p[RE_ROLL_USED] |= 1,
    }
    dodge(ctx, e, fx, true)
}

/// `StallingExtension::would_end_of_turn_trigger_stalling_roll(game, excluded)`: in a regular
/// turn up to turn 6 with the stalling check on, a team-mate of `excluded` holds the ball, is
/// active and is considered stalling. `None`: not decided here (the route search).
fn stalling_roll_at_end_of_turn(pos: &Position, excluded: Slot) -> Option<bool> {
    const LAST_STALLING_TURN: i16 = 6;
    let turn = &pos.turn[!pos.g.home_playing as usize];
    if pos.g.turn_mode != TurnMode::Regular
        || pos.g.options & opt::ENABLE_STALLING_CHECK == 0
        || turn.turn_nr > LAST_STALLING_TURN
    {
        return Some(false);
    }
    let first = if is_home_slot(excluded) { 0 } else { TEAM_SLOTS };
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
            Err(_) => return None,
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
fn dodge_skill_canceled(pos: &Position, from: Coord) -> bool {
    dodge_skill(pos).is_some() && opponent_next_to(pos, from, prop::CANCELS_CAN_REROLL_DODGE)
}

/// `dodge_1121(do_roll)` and `handle_status`.
fn dodge<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, do_roll: bool) -> Flow {
    let slot = ctx.pos.acting.slot;
    let using_dt = e.p[USING_DIVING_TACKLE] != 0;
    let decided = using_dt || e.phase & DT_SET != 0;
    if do_roll {
        let roll = ctx.dice.d6(RollKind::Dodge);
        e.p[ROLL] = roll as i16;
        fx.publish(ParamKey::DodgeRoll, roll);
        fx.publish(ParamKey::ModifierChoiceOffered, 0);
    }
    let pos = &mut ctx.pos;
    let p = &pos.players[slot as usize];
    let from = Coord::unpack(e.p[FROM]);
    let to = if e.p[TO] == 0 { from } else { Coord::unpack(e.p[TO]) };
    let base = p.stats[stat::AG] as i32 + modifier_sum(pos, from, to);
    let roll = e.p[ROLL] as i32;
    let minimum = (base + if using_dt { 2 } else { 0 }).max(2);
    let w = e.p[RE_ROLL_USED];
    if reroll::skill_roll_successful(roll, minimum) {
        // `diving_tackle_look_ahead`
        if !decided
            && has_eligible_diving_tackler(pos, from, to)
            && !reroll::skill_roll_successful(roll, (base + 2).max(2))
        {
            return Flow::Unported;
        }
        // `handle_status` for a success.
        let re_rolled =
            reroll::action_of(w, RR_SHIFT) == action::DODGE && reroll::source_of(w, RR_SHIFT) != source::NONE;
        fx.publish(ParamKey::ReRollUsed, (w & 1 != 0 || re_rolled) as i32);
        return Flow::Next;
    }
    // `offer_rescue`: the modifier choice (Break Tackle, the skill that ignores the dodge
    // modifiers) is not held.
    if p.has_skill(SkillId::BreakTackle) || p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL) {
        return Flow::Unported;
    }
    let re_roll_possible = !decided && w & 1 == 0 && reroll::action_of(w, RR_SHIFT) != action::DODGE;
    if re_roll_possible {
        reroll::set_action(&mut e.p[RE_ROLL_USED], RR_SHIFT, action::DODGE);
        let canceled = dodge_skill_canceled(pos, from);
        if let (Some(skill), false) = (dodge_skill(pos), canceled) {
            // The coach decides himself when the fall would cost a team-mate a stalling roll.
            match stalling_roll_at_end_of_turn(pos, slot) {
                Some(false) => {}
                _ => return Flow::Unported,
            }
            e.p[RE_ROLL_USED] |= 1;
            reroll::set_source(&mut e.p[RE_ROLL_USED], RR_SHIFT, reroll::source_of_skill(skill));
            // The result of `use_reroll` is not read.
            reroll::use_skill(pos, slot, skill);
            return dodge(ctx, e, fx, true);
        }
        match reroll::choice(pos, action::DODGE, canceled) {
            Choice::Unknown => return Flow::Unported,
            Choice::Asked(_) => return Flow::Continue,
            Choice::None => {}
        }
    }
    fail_dodge(ctx, e, fx)
}

/// `fail_dodge`, reached through `handle_status` or straight from a declined or unusable
/// re-roll.
fn fail_dodge<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    // `handle_status`: with the option the dodger stays up; a declined or unusable re-roll
    // falls all the same. The two are not told apart here.
    if pos.g.options & opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE != 0 {
        return Flow::Unported;
    }
    // `find_adjacent_opposing_players_with_property(game, acting, from, ARM_BAR, true)` less
    // the thrower: the opponents next to the square left who have tackle zones, are able to
    // move and add to the armour or injury roll. One is taken as he is; the coach picks among
    // several (the player choice, not held).
    let opp_home = !is_home_slot(pos.acting.slot);
    let mut arm_bar = NO_SLOT;
    for c in Coord::unpack(e.p[FROM]).neighbours() {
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
            if arm_bar != NO_SLOT {
                return Flow::Unported;
            }
            arm_bar = s;
        }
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
            let Some(w) = coord_word(p.v) else { return Recv::Unknown };
            e.p[if p.key == ParamKey::CoordinateFrom { FROM } else { TO }] = w;
        }
        ParamKey::DodgeRoll => e.p[ROLL] = p.v as i16,
        ParamKey::UsingDivingTackle => {
            e.p[USING_DIVING_TACKLE] = (p.v != 0) as i16;
            e.phase |= DT_SET;
        }
        ParamKey::ReRollUsed => e.p[RE_ROLL_USED] = (e.p[RE_ROLL_USED] & !1) | (p.v != 0) as i16,
        ParamKey::UsingBreakTackle
        | ParamKey::UsingModifyingSkill
        | ParamKey::SelectedDodgeModifierSkills
        | ParamKey::ModifierChoiceOffered => {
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
        // Break Tackle offers a modifier, Arm Bar adds to the roll, the option keeps the dodger
        // up.
        let mut c = ctx(&[2]);
        used(&mut c);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BreakTackle);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        let mut c = ctx(&[2]);
        used(&mut c);
        c.pos.g.options |= opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE;
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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
        let mut c = dodger_with(&[2], Some(SkillId::Dodge), 0);
        carrier(&mut c);
        assert_eq!(stalling_roll_at_end_of_turn(&c.pos, 3), Some(true));
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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

    #[test]
    fn a_diving_tackler_that_could_flip_the_roll_is_unported() {
        // AG 3, roll 4: with Diving Tackle 5+ would fail
        let mut c = ctx(&[4]);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        // roll 5 holds against the +2
        let mut c = ctx(&[5]);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::DivingTackle));
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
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
    fn parameters_the_payload_cannot_hold_are_unknown_when_set() {
        let mut e = entry();
        for key in [ParamKey::UsingBreakTackle, ParamKey::UsingModifyingSkill, ParamKey::SelectedDodgeModifierSkills, ParamKey::ModifierChoiceOffered] {
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), Recv::Pass);
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Unknown);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: 0 }), Recv::Unknown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ReRollUsed, v: 1 }), Recv::Pass);
        assert_eq!(e.p[RE_ROLL_USED], 1);
    }
}
