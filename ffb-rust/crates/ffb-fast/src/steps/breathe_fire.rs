//! bb2025 `StepBreatheFire`: `ffb-engine/src/step/bb2025/block/step_breathe_fire.rs`, in full.
//!
//! A block that breathes no fire (no acting player, no skill with
//! `canPerformArmourRollInsteadOfBlockThatMightFailWithTurnover`, or USING_BREATHE_FIRE false):
//! the next step. The fire:
//!
//! 1. Breathe Fire (the only skill of the property; REGULAR usage) is marked used.
//! 2. The re-roll answer (the re-rolled action BREATHE_FIRE): a source that works clears the
//!    result; a declined offer or a source that does not work keeps it.
//! 3. Without a result, the roll: one d6. A defender of strength above 4 is a strong opponent:
//!    the effective roll is one less. 6 KNOCK_DOWN; 1, or an effective 1, FAILURE; an effective
//!    roll below 4 NO_EFFECT; else PRONE. A knock-down: `handle_injury` with
//!    `InjuryTypeBreatheFire` on the defender, mode DEFENDER (`injury::handle_breathe_fire`),
//!    and the steady-footing context of its drop-player context (eligible for Safe Pair of
//!    Hands, no armour break required, no end of turn, the label on success) is published;
//!    the next step. Any other first result raises the re-roll offer (`reroll::ask`): the step
//!    waits with the team re-roll as its source.
//! 4. The result: FAILURE, the breather's own injury in the mode ATTACKER with himself as
//!    attacker, its context with the end of the turn and the label on failure, the next step;
//!    NO_EFFECT, the defender is no longer a selected blitz target, the end label; PRONE, the
//!    same, the defender is dropped (`injury::drop_player`, eligible for Safe Pair of Hands,
//!    mode DEFENDER), the label on success.
//!
//! The context's label is the one its kind and mode name (`injury::kind::context_label`).
//!
//! Unported: labels other than DEFENDER_DROPPED on success and ATTACKER_DROPPED on failure; a
//! fire without a defender; the property without the skill; an offer `reroll::offer` or a
//! source `reroll::use_source` does not decide; a fire `injury::handle_breathe_fire` does not
//! hold (m37 round 8: the "for SPP" type of a Violent Innovator is held, as the plain one); a
//! Ball and Chain defender whose own injury
//! `injury::handle_ball_and_chain` does not hold.
//!
//! Payload: the three labels, `using_breathe_fire`, the re-roll state ([`RR`], `reroll`
//! convention, shift 0) and the result `status` above it.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey, SkillId};
use crate::injury::{drop_player, handle_breathe_fire, kind, DropCtx, Injury, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::stat;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const GOTO_ON_FAILURE: usize = 1;
pub const GOTO_ON_END: usize = 2;
pub const USING: usize = 3;
/// The re-roll state (`reroll` payload convention, shift 0), and the result at
/// [`STATUS_SHIFT`] ([`status`]).
pub const RR: usize = 4;
pub const STATUS_SHIFT: u8 = reroll::BITS;
const STATUS_MASK: i16 = 7 << STATUS_SHIFT;

/// `BreatheFireResult` values: the index in [`STATUS_NAMES`] + 1, 0 = none.
pub mod status {
    pub const NONE: i16 = 0;
    pub const FAILURE: i16 = 1;
    pub const NO_EFFECT: i16 = 2;
    pub const PRONE: i16 = 3;
    pub const KNOCK_DOWN: i16 = 4;
}

/// The JSON names of the [`status`] values (`result.name()`), in their order.
pub const STATUS_NAMES: &[&str] = &["FAILURE", "NO_EFFECT", "PRONE", "KNOCK_DOWN"];

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::flag("usingBreatheFire", USING),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
    Field::new("status", RR, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 3),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

fn status_of(e: &Entry) -> i16 {
    (e.p[RR] & STATUS_MASK) >> STATUS_SHIFT
}

fn set_status(e: &mut Entry, s: i16) {
    e.p[RR] = (e.p[RR] & !STATUS_MASK) | (s << STATUS_SHIFT);
}

/// `evaluate(roll, effective_roll)`.
const fn evaluate(roll: i32, effective: i32) -> i16 {
    if roll == 6 {
        status::KNOCK_DOWN
    } else if roll == 1 || effective == 1 {
        status::FAILURE
    } else if effective < 4 {
        status::NO_EFFECT
    } else {
        status::PRONE
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &ctx.pos.players[slot as usize];
    if !p.has_prop(prop::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL_WITH_TURNOVER) || e.p[USING] == 0 {
        return Flow::Next;
    }
    let defender = ctx.pos.g.defender;
    if !p.has_skill(SkillId::BreatheFire)
        || defender == NO_SLOT
        || Some(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8)) != kind::context_label(kind::BREATHE_FIRE, ApothecaryMode::Defender)
        || Some(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8)) != kind::context_label(kind::BREATHE_FIRE, ApothecaryMode::Attacker)
    {
        // (a) Breathe Fire is the one skill with the property; a block has its defender; the
        // block sequence pushes the step with the two context labels.
        debug_assert!(false, "a Breathe Fire step without the skill, the defender or its labels");
        return Flow::Unported;
    }
    // The re-roll answer first (the skill mark below does not change what it reads), so that an
    // undecided source changes nothing.
    match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::BREATHE_FIRE) {
        Answered::ReRoll => set_status(e, status::NONE),
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::First | Answered::Unknown) => debug_assert!(r != Answered::Unknown, "an undecided re-roll"),
    }
    reroll::mark_skill_used(&mut ctx.pos, slot, SkillId::BreatheFire);
    if status_of(e) == status::NONE {
        let roll = ctx.dice.d6(RollKind::Other);
        let strong = ctx.pos.players[defender as usize].stats[stat::ST] > 4;
        let result = evaluate(roll, if strong { roll - 1 } else { roll });
        // `ReportBreatheFire(acting, KNOCK_DOWN, roll, 3 strong else 2, reRolled, defender,
        // strong, result)`: re-rolled is the recorded action alone.
        if D::RECORDS {
            let re_rolled = reroll::action_of(e.p[RR], 0) == action::BREATHE_FIRE;
            ctx.dice.report(crate::report::Rep::BreatheFire { slot, defender, roll: roll as i8, re_rolled, strong, result: result as u8 });
        }
        set_status(e, result);
        if result == status::KNOCK_DOWN {
            let Some(injury) = handle_breathe_fire(ctx, slot, defender, ApothecaryMode::Defender) else {
                // (c) `handle_breathe_fire` refuses only Dwarfen Grit and the bb2016 defender
                // properties.
                debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            publish(fx, injury, false);
            return Flow::Next;
        }
        match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::BREATHE_FIRE) {
            Offer::Asked => return Flow::Continue,
            o => debug_assert!(o == Offer::None, "reroll::ask is total since m37"),
        }
    }
    match status_of(e) {
        status::KNOCK_DOWN => Flow::Next,
        status::FAILURE => {
            let Some(injury) = handle_breathe_fire(ctx, slot, slot, ApothecaryMode::Attacker) else {
                // The ATTACKER mode refuses only Dwarfen Grit and the bb2016 defender properties.
                debug_assert!(false, "Dwarfen Grit is refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            publish(fx, injury, true);
            Flow::Next
        }
        status::NO_EFFECT => {
            remove_selected_blitz_target(ctx, defender);
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
        }
        _ => {
            remove_selected_blitz_target(ctx, defender);
            // A Ball and Chain defender takes his own injury instead (`drop_player`).
            if drop_player(ctx, fx, defender, true, ApothecaryMode::Defender).is_err() {
                // (a) `drop_player` refuses only the mode THROWN_PLAYER.
                debug_assert!(false, "drop_player refused the DEFENDER mode");
                return Flow::Unported;
            }
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8))
        }
    }
}

fn remove_selected_blitz_target<D: Dice>(ctx: &mut Ctx<D>, defender: crate::board::Slot) {
    if let Some(s) = ctx.pos.board.state(defender) {
        ctx.pos.board.set_state(defender, s.change_selected_blitz_target(false));
    }
}

/// The steady-footing context of a fire result: a plain drop-player context.
fn publish(fx: &mut Fx, injury: Injury, end_turn: bool) {
    let context = DropCtx {
        injury,
        end_turn,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
}

/// `handle_command`: a declined offer clears the source; the step runs again, whatever the
/// command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::DECLINE_RE_ROLL {
        reroll::set_source(&mut e.p[RR], 0, reroll::source::NONE);
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::UsingBreatheFire => e.p[USING] = (p.v != 0) as i16,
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
    use crate::pstate::{PState, BIT_ACTIVE, BIT_SELECTED_BLITZ_TARGET, PRONE, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 3;
    const DEF: u8 = 40;

    fn position(fire: bool) -> Position {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        pos.players[DEF as usize].stats[stat::ST] = 3;
        pos.players[DEF as usize].stats[stat::AV] = 8;
        pos.players[ATT as usize].stats[stat::AV] = 8;
        if fire {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::BreatheFire);
            pos.players[ATT as usize].set_skills(skills);
        }
        pos
    }

    fn ctx(fire: bool) -> Ctx<SeededDice> {
        Ctx { pos: position(fire), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::BreatheFire);
        for (key, v) in [
            (ParamKey::GotoLabelOnSuccess, Label::DEFENDER_DROPPED as i32),
            (ParamKey::GotoLabelOnFailure, Label::ATTACKER_DROPPED as i32),
            (ParamKey::GotoLabelOnEnd, Label::END_BLOCKING as i32),
            (ParamKey::UsingBreatheFire, using as i32),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// Dice in the order they are asked for.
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

    fn fixed(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut c = Ctx { pos: position(true), dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn context(fx: &Fx) -> DropCtx {
        let Some(Param { key: ParamKey::SteadyFootingContext, v }) = fx.published(0) else { panic!("no context") };
        assert!(fx.published(1).is_none());
        Sfc::unpack(v).and_then(Sfc::drop_context).unwrap()
    }

    /// `not_using_breathe_fire_returns_next_step`, `no_effect_result_gotos_goto_on_end` (its
    /// no-skill fallback), `set_parameter_goto_on_end_accepted`.
    #[test]
    fn a_block_that_breathes_no_fire_goes_on() {
        assert_eq!(run(&mut ctx(false), &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut step(false)), Flow::Next);
        let mut c = ctx(true);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        let labels = [Label::DEFENDER_DROPPED as i16, Label::ATTACKER_DROPPED as i16, Label::END_BLOCKING as i16, 1];
        assert_eq!(step(true).p[..4], labels);
    }

    /// `evaluate_roll_6_is_knock_down`, `evaluate_roll_1_is_failure`,
    /// `evaluate_effective_roll_below_4_is_no_effect`, `evaluate_effective_roll_4_or_more_is_prone`,
    /// `report_breathe_fire_minimum_roll_strong_vs_normal`.
    #[test]
    fn the_roll_is_evaluated() {
        assert_eq!(evaluate(6, 6), status::KNOCK_DOWN);
        assert_eq!(evaluate(6, 5), status::KNOCK_DOWN);
        assert_eq!(evaluate(1, 1), status::FAILURE);
        assert_eq!(evaluate(2, 1), status::FAILURE);
        assert_eq!(evaluate(3, 2), status::NO_EFFECT);
        assert_eq!(evaluate(4, 3), status::NO_EFFECT);
        assert_eq!(evaluate(2, 2), status::NO_EFFECT);
        assert_eq!(evaluate(4, 4), status::PRONE);
        assert_eq!(evaluate(5, 5), status::PRONE);
        assert_eq!(evaluate(5, 4), status::PRONE);
    }

    /// A 6: the defender's injury (armour 3+4 holds: prone), its steady-footing context in the
    /// mode DEFENDER with the breather as attacker; the skill is marked used; no offer.
    #[test]
    fn a_knock_down_hits_the_defender() {
        let mut c = fixed(&[6, 3, 4], 1);
        let mut e = step(true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let d = context(&fx);
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (DEF, ATT, kind::BREATHE_FIRE));
        assert_eq!((d.injury.mode, d.injury.base, d.injury.armor_broken), (ApothecaryMode::Defender, PRONE, false));
        assert!(!d.end_turn && d.eligible_for_safe_pair_of_hands && !d.requires_armour_break);
        assert!(c.pos.acting.used_skills.has(SkillId::BreatheFire));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls, status_of(&e)), (3, 1, status::KNOCK_DOWN));
    }

    /// A 1 with no re-roll: the breather's own injury, mode ATTACKER, himself the attacker, the
    /// end of the turn. A strong defender (strength 5) turns a 2 into a failure too.
    #[test]
    fn a_failure_hits_the_breather() {
        for (roll, st) in [(1, 3), (2, 5)] {
            let rolls: &'static [i32] = if roll == 1 { &[1, 6, 5, 3, 4] } else { &[2, 6, 5, 3, 4] };
            let mut c = fixed(rolls, 0);
            c.pos.players[DEF as usize].stats[stat::ST] = st;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
            let d = context(&fx);
            assert_eq!((d.injury.defender, d.injury.attacker, d.injury.mode), (ATT, ATT, ApothecaryMode::Attacker));
            assert!(d.end_turn && d.injury.armor_broken);
            assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::ATTACKER_DROPPED));
        }
    }

    /// NO_EFFECT: the defender is no longer a blitz target, the end label. PRONE: the same, he is
    /// dropped, the label on success.
    #[test]
    fn no_effect_and_prone() {
        let mut c = fixed(&[3], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Goto(Label::END_BLOCKING));
        assert!(fx.published(0).is_none());
        let s = c.pos.board.state(DEF).unwrap();
        assert!(!s.is_selected_blitz_target() && s.base() == STANDING);

        let mut c = fixed(&[4], 0);
        assert_eq!(start(&mut c, &mut step(true), &mut Box::new(Fx::new())), Flow::Goto(Label::DEFENDER_DROPPED));
        let s = c.pos.board.state(DEF).unwrap();
        assert!(!s.is_selected_blitz_target() && s.base() == PRONE);
    }

    /// `the_re_roll_dialog_carries_the_breathe_fire_messages` (the offer of a result that is no
    /// knock-down): the step waits with the result and the team re-roll recorded; accepted, the
    /// re-roll is spent and the die rolled again; declined, the result stands.
    #[test]
    fn the_re_roll_offer_is_answered() {
        let mut c = fixed(&[3, 6, 3, 4], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::BREATHE_FIRE, reroll::source::TEAM));
        assert_eq!(status_of(&e), status::NO_EFFECT);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, status_of(&e)), (0, status::KNOCK_DOWN));
        assert_eq!(context(&fx).injury.defender, DEF);

        let mut c = fixed(&[1, 6, 6, 3, 4], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 5));
        assert_eq!(context(&fx).injury.defender, ATT);

        // A re-rolled result is final: no second offer.
        let mut c = fixed(&[2, 4], 2);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Box::new(Fx::new())), Flow::Goto(Label::DEFENDER_DROPPED));
        assert_eq!(c.pos.turn[0].rerolls, 1);
    }

    /// The refusals: other labels, no defender, a Ball and Chain defender whose injury is not
    /// held.
    #[test]
    fn the_fires_not_held_are_unported() {
        let mut c = ctx(true);
        let mut e = step(true);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_BLOCKING as i32 });
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut e));
        let mut c = ctx(true);
        c.pos.g.defender = NO_SLOT;
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut step(true)));
        // (A Ball and Chain defender's own injury is held, `injury::handle_ball_and_chain`, a
        // niggling injury too.)
    }

    /// `json_round_trip`: the status takes three bits above the re-roll state.
    #[test]
    fn the_status_field() {
        let f = FIELDS.iter().find(|f| f.json == "status").unwrap();
        assert_eq!((f.at, f.shift, f.bits, f.bias), (RR, 8, 3, 1));
        let mut e = step(true);
        set_status(&mut e, status::KNOCK_DOWN);
        reroll::set_action(&mut e.p[RR], 0, action::BREATHE_FIRE);
        reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
        assert_eq!(status_of(&e), status::KNOCK_DOWN);
        assert_eq!(STATUS_NAMES[status::KNOCK_DOWN as usize - 1], "KNOCK_DOWN");
        assert_eq!(STATUS_NAMES[status::PRONE as usize - 1], "PRONE");
        set_status(&mut e, status::NONE);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::BREATHE_FIRE);
    }
}
