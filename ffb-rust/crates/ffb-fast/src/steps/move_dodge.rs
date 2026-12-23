//! bb2025 `StepMoveDodge`: `ffb-engine/src/step/bb2025/move_/step_move_dodge.rs`, the flow of
//! the newest revision (`execute_step_1121`, `dodge_1121`, `diving_tackle_look_ahead`,
//! `handle_status`), with the modifiers of
//! `ffb-engine/src/util/dodge_modifier_selection_service.rs` for no selected skill.
//!
//! Ported: no dodge; a dodge roll that succeeds and that no eligible Diving Tackle could turn
//! into a failure; the second evaluation of the kept die after Diving Tackle was decided, when
//! it still succeeds.
//!
//! A failed roll with nothing to offer falls: no re-roll offer (`injury::no_re_roll_offer`), no
//! Dodge, Break Tackle or modifier-ignoring skill, the option `standFirmNoDropOnFailedDodge`
//! off and no opposing arm bar player next to the square left. The steady-footing context
//! "fall of type DropDodge" is published and the step goes to its failure label.
//!
//! Unported: every other failed roll (drawn first: re-roll, modifier choice, arm bar), a
//! success that Diving Tackle could flip (the rescue offer), a dodger that ignores tackle zones
//! when dodging (whether the property is cancelled is not carried), no acting player, and an
//! entry loaded from JSON whose `usingDivingTackle` reads false (absent and false load alike).
//!
//! Payload: the failure label, from, to (`Coord::pack`, 0 = none), the dodge roll, using
//! diving tackle (1 = `Some(true)`), re-roll used. `Entry::phase`: [`BUILT`] when a sequence
//! gave the failure label, [`DT_SET`] when USING_DIVING_TACKLE arrived (`Some(..)`).
//! Not held: break tackle, the modifying and modifier-ignoring skills, the selected modifier
//! skills, the offered modifier choice, the arm bar, the re-roll state.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId};
use crate::geom::Coord;
use crate::injury::{fall, no_re_roll_offer, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::has_eligible_diving_tackler;
use crate::props::prop;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{ap, opt, stat, Position};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const FROM: usize = 1;
pub const TO: usize = 2;
pub const ROLL: usize = 3;
pub const USING_DIVING_TACKLE: usize = 4;
pub const RE_ROLL_USED: usize = 5;

pub const BUILT: u8 = 1;
pub const DT_SET: u8 = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("coordinateFrom", FROM, FieldKind::Coord, 0),
    Field::new("coordinateTo", TO, FieldKind::Coord, 0),
    Field::new("dodgeRoll", ROLL, FieldKind::Int, 0),
    Field::flag("usingDivingTackle", USING_DIVING_TACKLE),
    Field::flag("reRollUsed", RE_ROLL_USED),
];
pub const UNSET: &[&str] = &[
    "reRolledAction",
    "reRollSource",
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

/// `DiceInterpreter::is_skill_roll_successful`.
fn skill_roll_successful(roll: i32, minimum: i32) -> bool {
    roll == 6 || (roll != 1 && roll >= minimum)
}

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
/// tackle zone for dodging), 1 when an opponent with tackle zones on or next to `from` makes
/// dodging harder, -1 each for Two Heads and Titchy.
fn modifier_sum(pos: &Position, from: Coord, to: Coord) -> i32 {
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
    for c in to.neighbours() {
        if marks(c, prop::HAS_NO_TACKLEZONE_FOR_DODGING, false) {
            sum += 1;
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
    if e.phase & BUILT == 0 && e.p[USING_DIVING_TACKLE] == 0 {
        return Flow::Unported;
    }
    // `using_diving_tackle`: decided (true / false) or not yet.
    let using_dt = e.p[USING_DIVING_TACKLE] != 0;
    let decided = using_dt || e.phase & DT_SET != 0;
    // `dodge_1121(do_roll)`: no re-roll and no modifier choice is held.
    if !decided {
        let roll = ctx.dice.d6(RollKind::Dodge);
        e.p[ROLL] = roll as i16;
        fx.publish(ParamKey::DodgeRoll, roll);
        fx.publish(ParamKey::ModifierChoiceOffered, 0);
    }
    let pos = &ctx.pos;
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        return Flow::Unported;
    }
    let from = Coord::unpack(e.p[FROM]);
    let to = if e.p[TO] == 0 { from } else { Coord::unpack(e.p[TO]) };
    let base = p.stats[stat::AG] as i32 + modifier_sum(pos, from, to);
    let roll = e.p[ROLL] as i32;
    let minimum = (base + if using_dt { 2 } else { 0 }).max(2);
    if !skill_roll_successful(roll, minimum) {
        // `offer_rescue`: a modifier choice (Break Tackle, the skill that ignores the dodge
        // modifiers) and a re-roll (Dodge, the team's, a single-die skill, Pro) are not held:
        // the fall only when none can come.
        if !no_re_roll_offer(pos)
            || p.has_skill(SkillId::Dodge)
            || p.has_skill(SkillId::BreakTackle)
            || p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
        {
            return Flow::Unported;
        }
        // `handle_status`: with the option the dodger stays up.
        if pos.g.options & opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE != 0 {
            return Flow::Unported;
        }
        // `fail_dodge`: an opponent next to the square left who adds to the armour or injury
        // roll (Arm Bar) is not held.
        let opp_home = !is_home_slot(slot);
        for c in from.neighbours() {
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s != NO_SLOT && is_home_slot(s) == opp_home && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE) {
                return Flow::Unported;
            }
        }
        fx.publish(ParamKey::SteadyFootingContext, Sfc::Type(fall::DODGE).pack());
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
    }
    // `diving_tackle_look_ahead`
    if !decided && has_eligible_diving_tackler(pos, from, to) && !skill_roll_successful(roll, (base + 2).max(2)) {
        return Flow::Unported;
    }
    // `handle_status` for a success.
    fx.publish(ParamKey::ReRollUsed, (e.p[RE_ROLL_USED] != 0) as i32);
    Flow::Next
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
        ParamKey::ReRollUsed => e.p[RE_ROLL_USED] = (p.v != 0) as i16,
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
        // The Dodge skill re-rolls, Break Tackle offers a modifier, Arm Bar adds to the roll,
        // the option keeps the dodger up.
        for skill in [SkillId::Dodge, SkillId::BreakTackle] {
            let mut c = ctx(&[2]);
            used(&mut c);
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[3].set_skills(skills);
            assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        }
        let mut c = ctx(&[2]);
        used(&mut c);
        opponent(&mut c, 40, Coord::new(4, 5), Some(SkillId::ArmBar));
        assert!(c.pos.players[40].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE));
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
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 1);
    }

    #[test]
    fn tackle_zones_on_the_target_square_count() {
        // one opponent next to (6,5): 4+
        let mut c = ctx(&[3]);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert_eq!(modifier_sum(&c.pos, FROM_SQ, TO_SQ), 1);
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
        let mut c = ctx(&[4]);
        opponent(&mut c, 40, Coord::new(7, 5), None);
        assert_eq!(run(&mut c, &mut entry()), Flow::Next);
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
        assert_eq!(run(&mut c, &mut entry()), Flow::Unported);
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
        e.p[ROLL] = 4;
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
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
    fn a_loaded_entry_without_a_decision_is_unported() {
        let mut c = ctx(&[]);
        let mut e = Entry::new(StepId::MoveDodge);
        e.p[FROM] = FROM_SQ.pack();
        assert_eq!(run(&mut c, &mut e), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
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
