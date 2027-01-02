//! `StepProjectileVomit`: `ffb-engine/src/step/mixed/block/step_projectile_vomit.rs`.
//!
//! Ported: a block that is no vomit attack (no acting player, no skill for it, or USING_VOMIT
//! false): the next step. The vomit attack, in full:
//!
//! 1. the re-roll answer (`reroll::answered`, the re-rolled action PROJECTILE_VOMIT): declined,
//!    or a source that does not work, is a failed vomit without a new roll;
//! 2. the skill with `canPerformArmourRollInsteadOfBlockThatMightFail` is marked used;
//! 3. the roll: one d6, 2 or more. A success: `handle_injury` with `InjuryTypeProjectileVomit`
//!    on the defender, mode DEFENDER (`injury::handle_vomit`), and its drop-player context
//!    (eligible for Safe Pair of Hands, requires an armour break, no end of turn, the label on
//!    success) is published. A failed first roll: the re-roll offer (`reroll::ask`: the step
//!    waits with the team re-roll as source), else, like a failed re-roll, the vomiter's own
//!    injury in the mode ATTACKER with himself as attacker (SELF_INJURY_HAS_ATTACKER), its
//!    context with the label on failure. Then the next step.
//!
//! The context's label is the one its kind and mode name (`injury::kind::context_label`).
//!
//! Unported: labels other than DEFENDER_DROPPED on success and ATTACKER_DROPPED on failure; a
//! vomit attack without a defender; a vomiter with more than one skill of the property; an
//! offer `reroll::offer` does not decide; a vomit `injury::handle_vomit` does not hold; a
//! command other than the two re-roll answers.
//!
//! Payload: the two labels, `using_vomit`, the re-roll state ([`RR`], `reroll` convention,
//! shift 0).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey, SkillId};
use crate::injury::{handle_vomit, kind, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::steps::Field;

pub const GOTO_ON_SUCCESS: usize = 0;
pub const GOTO_ON_FAILURE: usize = 1;
pub const USING: usize = 2;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 3;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("usingVomit", USING),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `DiceInterpreter::minimum_roll_projectile_vomit`.
const MINIMUM_ROLL: i32 = 2;

/// The one skill of the player with the vomit property, `None` for none or several.
fn vomit_skill(p: &crate::state::PlayerData) -> Option<SkillId> {
    let mut found = None;
    for s in SkillId::ALL.iter().copied() {
        if p.has_skill(s) && skill_props(s).has(prop::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL) {
            if found.is_some() {
                return None;
            }
            found = Some(s);
        }
    }
    found
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || e.p[USING] == 0 {
        return Flow::Next;
    }
    if !ctx.pos.players[slot as usize].has_prop(prop::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL) {
        return Flow::Next;
    }
    let defender = ctx.pos.g.defender;
    let success_label = kind::context_label(kind::PROJECTILE_VOMIT, ApothecaryMode::Defender);
    let failure_label = kind::context_label(kind::PROJECTILE_VOMIT, ApothecaryMode::Attacker);
    if defender == NO_SLOT
        || Some(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8)) != success_label
        || Some(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8)) != failure_label
    {
        // (a) A block has its defender; the block sequence pushes the step with the two
        // context labels.
        debug_assert!(false, "a vomit step without the defender or its labels");
        return Flow::Unported;
    }
    let Some(skill) = vomit_skill(&ctx.pos.players[slot as usize]) else {
        // (m37 round 6, class c) The prop above holds, so `vomit_skill` finds one; two (Projectile
        // Vomit with Putrid Regurgitation) are refused at entry.
        debug_assert!(false, "Projectile Vomit with Putrid Regurgitation is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    // The re-roll answer first (the skill mark below does not change what it reads), so that an
    // undecided source changes nothing.
    let re_rolled = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::PROJECTILE_VOMIT) {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            None
        }
        Answered::ReRoll => Some(true),
        Answered::First => Some(false),
    };
    reroll::mark_skill_used(&mut ctx.pos, slot, skill);
    let drop_self = match re_rolled {
        None => true,
        Some(re_rolled) => {
            let roll = ctx.dice.d6(RollKind::Other);
            // `ReportProjectileVomit(acting, successful, roll, 2, reRolled, defender)`.
            if D::RECORDS {
                use crate::report::{Rep, SkillRollId};
                ctx.dice.report(Rep::SkillRoll { id: SkillRollId::ProjectileVomit, slot, ok: roll >= MINIMUM_ROLL, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: defender });
            }
            if roll >= MINIMUM_ROLL {
                let Some(injury) = handle_vomit(ctx, slot, defender, ApothecaryMode::Defender) else {
                    // (m37 round 6, class c) `handle_vomit` refuses a vomiter with an injury
                    // modification (Old Pro, Savage Mauling: never with a vomit skill), the bb2016
                    // defender properties and Dwarfen Grit, all refused at entry.
                    debug_assert!(false, "a vomiter's injury modification is refused at entry (entry::class_c)");
                    return Flow::Unported;
                };
                publish(fx, injury);
                return Flow::Next;
            }
            if re_rolled {
                true
            } else {
                match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::PROJECTILE_VOMIT) {
                    Offer::Asked => return Flow::Continue,
                    o => {
                        debug_assert!(o == Offer::None, "reroll::ask is total since m37");
                        true
                    }
                }
            }
        }
    };
    debug_assert!(drop_self);
    let Some(injury) = handle_vomit(ctx, slot, slot, ApothecaryMode::Attacker) else {
        // (m37 round 6, class c) As above.
        debug_assert!(false, "a vomiter's injury modification is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    publish(fx, injury);
    Flow::Next
}

/// The drop-player context of a vomit result.
fn publish(fx: &mut Fx, injury: crate::injury::Injury) {
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: true,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
}

/// `handle_command`: a declined offer clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::UsingVomit => e.p[USING] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::pstate::{KNOCKED_OUT, STUNNED, UNKNOWN};
    use crate::rules::act;
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 3;
    const DEF: u8 = 40;

    fn ctx(vomit: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        if vomit {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::ProjectileVomit);
            pos.players[ATT as usize].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::ProjectileVomit);
        for (key, v) in [
            (ParamKey::GotoLabelOnSuccess, Label::DEFENDER_DROPPED as i32),
            (ParamKey::GotoLabelOnFailure, Label::ATTACKER_DROPPED as i32),
            (ParamKey::UsingVomit, using as i32),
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

    /// `without_vomit_skill_returns_next`, `using_vomit_false_returns_next`,
    /// `no_acting_player_returns_next`, `set_parameter_using_vomit`, `set_parameter_goto_labels`.
    #[test]
    fn a_block_that_is_no_vomit_attack_goes_on() {
        assert_eq!(run(&mut ctx(false), &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut step(false)), Flow::Next);
        let mut c = ctx(true);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        assert_eq!(step(true).p[..3], [Label::DEFENDER_DROPPED as i16, Label::ATTACKER_DROPPED as i16, 1]);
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
        let c = ctx(true);
        let mut c = Ctx { pos: c.pos, dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.players[DEF as usize].stats[crate::state::stat::AV] = 8;
        c.pos.players[ATT as usize].stats[crate::state::stat::AV] = 8;
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn context(fx: &Fx) -> DropCtx {
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        assert!(fx.published(1).is_none());
        DropCtx::unpack(v).unwrap()
    }

    /// `projectile_vomit_report_added_on_roll`, `both_vomit_drop_contexts_require_armour_break`:
    /// a roll of 2 hits the defender (mode DEFENDER, the vomiter as attacker); armour that holds
    /// leaves a result without an injury; the skill is marked used.
    #[test]
    fn a_successful_vomit_hits_the_defender() {
        let mut c = fixed(&[2, 4, 3], 0);
        let mut e = step(true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 3);
        let d = context(&fx);
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (DEF, ATT, kind::PROJECTILE_VOMIT));
        assert_eq!((d.injury.mode, d.injury.base, d.injury.armor_broken), (ApothecaryMode::Defender, UNKNOWN, false));
        assert!(d.requires_armour_break && d.eligible_for_safe_pair_of_hands && !d.end_turn);
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::DEFENDER_DROPPED));
        assert!(c.pos.acting.used_skills.has(SkillId::ProjectileVomit));

        // Broken armour (6+5 against 8), then the injury roll 4+5 = 9: knocked out.
        let mut c = fixed(&[6, 6, 5, 4, 5], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = context(&fx);
        assert_eq!((d.injury.base, d.injury.armor_broken), (KNOCKED_OUT, true));
    }

    /// `a_failed_vomit_names_the_vomiter_as_attacker_from_the_switch_on`: a roll of 1 with no
    /// re-roll to offer: the vomiter's own injury, mode ATTACKER, himself the attacker, the label
    /// on failure.
    #[test]
    fn a_failed_vomit_without_an_offer_hits_the_vomiter() {
        let mut c = fixed(&[1, 6, 5, 3, 4], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = context(&fx);
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.mode), (ATT, ATT, ApothecaryMode::Attacker));
        assert_eq!((d.injury.base, d.injury.armor_broken), (STUNNED, true));
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::ATTACKER_DROPPED));
    }

    /// `accepting_reroll_offer_stashes_source_and_consumes_trr`,
    /// `declining_reroll_offer_clears_source_and_does_not_consume_trr`: a failed first roll with
    /// a team re-roll waits with the source recorded; accepted, the team re-roll is spent and the
    /// roll made again; declined, nothing is spent and the vomiter is hit without a new roll.
    #[test]
    fn the_re_roll_offer_is_answered() {
        let mut c = fixed(&[1, 3, 2, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::PROJECTILE_VOMIT);
        assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.turn[0].rerolls, 0);
        assert_eq!(context(&fx).injury.defender, DEF);

        let mut c = fixed(&[1, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 3));
        let d = context(&fx);
        assert_eq!((d.injury.defender, d.injury.mode, d.injury.base), (ATT, ApothecaryMode::Attacker, UNKNOWN));
        // A failed re-roll is final: the vomiter.
        let mut c = fixed(&[1, 1, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(context(&fx).injury.defender, ATT);
    }

    /// util_server_injury.rs `handle_injury` (Java :115-133) with injury_type_projectile_vomit.rs
    /// (`failed_armour_places_prone` false): a Ball & Chain defender rolls his armour (6 + 6);
    /// his stun (1 + 1) is a knock-out, with no apothecary.
    #[test]
    fn a_ball_and_chain_defender_is_vomited_on() {
        let mut c = fixed(&[4, 6, 6, 1, 1], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[DEF as usize].set_skills(skills);
        c.pos.turn[1].apothecaries = 1;
        c.pos.turn[0].apothecaries = 1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let i = context(&fx).injury;
        assert_eq!((i.defender, i.base, i.armor_broken, i.request), (DEF, KNOCKED_OUT, true, false));
    }

    /// The refusals: other labels, no defender, a vomiter with an injury modification skill (no
    /// die after the vomit roll).
    #[test]
    fn the_vomits_not_held_are_unported() {
        let mut c = ctx(true);
        let mut e = step(true);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_BLOCKING as i32 });
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut e));
        let mut c = ctx(true);
        c.pos.g.defender = NO_SLOT;
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut step(true)));
        let mut c = fixed(&[4], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ProjectileVomit);
        skills.insert(SkillId::OldPro);
        c.pos.players[ATT as usize].set_skills(skills);
        crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut step(true), &mut Box::new(Fx::new())));
    }
}
