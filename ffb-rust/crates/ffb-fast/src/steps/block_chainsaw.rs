//! bb2025 `StepBlockChainsaw`: `ffb-engine/src/step/bb2025/block/step_block_chainsaw.rs`.
//!
//! Ported: a block that is no chainsaw attack (no acting player, no skill that blocks like a
//! chainsaw, or USING_CHAINSAW false): the next step. The chainsaw attack, in full:
//!
//! 1. the re-roll answer (`reroll::answered`, the re-rolled action CHAINSAW): declined, or a
//!    source that does not work, is the kickback without a new roll;
//! 2. the unused skill with `blocksLikeChainsaw` is marked used, and in a Maximum Carnage
//!    action the unused skill with `canPerformSecondChainsawAttack`;
//! 3. the roll: one d6, 2 or more. A success with a defender: `handle_injury` with
//!    `InjuryTypeChainsaw` on him, mode DEFENDER (`injury::handle_chainsaw`, kind CHAINSAW), his
//!    selected-blitz-target bit cleared, and the drop-player context (eligible for Safe Pair of
//!    Hands, requires an armour break, already dropped when he lies prone or stunned, the end
//!    of the turn for the option "allAvBreaks") published. A success without a defender: the
//!    next step. A failed first roll: the re-roll offer (`reroll::ask`, the team re-roll as
//!    source), else, like a failed re-roll, the kickback: `InjuryTypeChainsaw` on the attacker
//!    in the mode ATTACKER with himself as attacker (kind CHAINSAW_KICKBACK), and its context
//!    (CHAINSAW_KICKBACK_KNOCKS_DOWN: no armour break required; the end of the turn by
//!    `causes_turn_over_chainsaw`, END_TURN without a knock-down for the option "kickback")
//!    as the STEADY_FOOTING_CONTEXT. Then the next step.
//!
//! The attacker's Old Pro (12-26, `injury::handle_chainsaw_modified`, on the chainsaw and on
//! the kickback): the alternate result goes to `Scalars::modified` (the index of its mode) for
//! `StepHandleDropPlayerContext`.
//!
//! Not carried: the chainsaw roll report, the skill-use report of the second attack, the sound.
//!
//! (m37 r5, class a: debug assertions) Labels other than DEFENDER_DROPPED on success and
//! ATTACKER_DROPPED on failure (no sequence gives them); an alternate result of an earlier
//! context still held (its consumer empties it; replaced).
//!
//! An option CHAINSAW_TURNOVER the steps do not name (`chainsaw_turnover::OTHER`, m37 round 8)
//! is none of the three values: no turnover on a successful chainsaw, a kickback ends the turn
//! only with the armour broken, and no END_TURN without the knock-down.
//!
//! Unported: a player with
//! the property through a temporary property or from several skills (the same for the second
//! attack's property); an attacker with `grantsSppFromSpecialActionsCas` through a temporary
//! property (the engine reads his skills for the "for SPP" type, `InjuryTypeChainsawForSpp`,
//! which `injury::handle_chainsaw` holds as the plain chainsaw); an offer `reroll::offer` does
//! not decide; an injury `injury::handle_chainsaw` does not hold. (Any command runs the step
//! again, as the engine's `handle_command` does; only the decline changes the payload.)
//!
//! Payload: the two labels, `using_chainsaw`, the re-roll state ([`RR`], `reroll` convention,
//! shift 0).

use crate::board::{Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey, PlayerAction};
use crate::injury::{handle_chainsaw_modified, kind, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, Prop};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::{chainsaw_turnover, Position};
use crate::steps::Field;

pub const GOTO_ON_SUCCESS: usize = 0;
pub const GOTO_ON_FAILURE: usize = 1;
pub const USING: usize = 2;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 3;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("usingChainsaw", USING),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `minimum_roll_chainsaw`.
pub const MINIMUM_ROLL: i32 = 2;

/// `UtilCards::get_unused_skill_with_property`: the one skill of `slot` with the property, if
/// it is not in his own used set. `Err`: the engine's pick is not decided here (see
/// `reroll::only_skill_with`).
/// (m37, class a: `only_skill_with` is always `Some` since the legal lane's merge; two skills
/// with one property on a player are its debug assertion.)
pub fn unused_skill_with(pos: &Position, slot: Slot, property: Prop) -> Option<crate::enums::SkillId> {
    let found = reroll::only_skill_with(pos, slot, property);
    debug_assert!(found.is_some(), "only_skill_with undecided");
    found.flatten().filter(|s| !pos.used[slot as usize].has(*s))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !ctx.pos.players[slot as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW) || e.p[USING] == 0 {
        return Flow::Next;
    }
    let defender = ctx.pos.g.defender;
    let turnover = ctx.pos.g.chainsaw_turnover;
    // (m37 r5, class a) The two sequences with this step (Block, BlitzBlock) give it
    // DEFENDER_DROPPED and ATTACKER_DROPPED, the labels the contexts' kinds name; others are a
    // debug assertion (the contexts go to the labels of their kinds all the same).
    #[cfg(not(test))]
    debug_assert!(
        Some(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8)) == kind::context_label(kind::CHAINSAW, ApothecaryMode::Defender)
            && Some(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8)) == kind::context_label(kind::CHAINSAW_KICKBACK, ApothecaryMode::Attacker),
        "BlockChainsaw with the labels {:?} / {:?}",
        e.p[GOTO_ON_SUCCESS],
        e.p[GOTO_ON_FAILURE]
    );
    // (Class c) The "for SPP" type through a temporary property (`UtilCards::has_skill_with_property`
    // reads skills only; no bb2025 source grants it for a time): a gate of `entry::class_c`.
    // (m37 round 8) An option value the steps do not name (`chainsaw_turnover::OTHER`) is held:
    // the engine compares with "never" / "allAvBreaks" (any case) and "kickback" (exact) only, so
    // any other value is none of the three.
    if ctx.pos.players[slot as usize].temp_props().has(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS) {
        debug_assert!(false, "a temporary SPP grant, refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    let chainsaw = unused_skill_with(&ctx.pos, slot, prop::BLOCKS_LIKE_CHAINSAW);
    let second = if ctx.pos.acting.action == Some(PlayerAction::MaximumCarnage) {
        unused_skill_with(&ctx.pos, slot, prop::CAN_PERFORM_SECOND_CHAINSAW_ATTACK)
    } else {
        None
    };
    // `ReportSkillUse(acting, second attack skill, true, PERFORM_SECOND_CHAINSAW_ATTACK)`: the
    // engine adds it at the mark, before the re-roll answer's reports.
    if D::RECORDS {
        if let Some(s) = second {
            use crate::report::{su, Rep};
            ctx.dice.report(Rep::SkillUse { slot, skill: s, used: true, use_: su::PERFORM_SECOND_CHAINSAW_ATTACK, null_skill: false });
        }
    }
    // The re-roll answer first (the skill marks below do not change what it reads), so that an
    // undecided source changes nothing.
    let re_rolled = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::CHAINSAW) {
        // (Not produced since m37.)
        Answered::Unknown => {
            debug_assert!(false, "reroll::answered: Unknown");
            None
        }
        Answered::Failed => None,
        Answered::ReRoll => Some(true),
        Answered::First => Some(false),
    };
    for s in [chainsaw, second].into_iter().flatten() {
        reroll::mark_skill_used(&mut ctx.pos, slot, s);
    }
    if let Some(re_rolled) = re_rolled {
        let roll = ctx.dice.d6(RollKind::Other);
        // `ReportChainsawRoll(acting, successful, roll, 2, reRolled, [], null)`.
        if D::RECORDS {
            use crate::report::{Rep, SkillRollId};
            ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Chainsaw, slot, ok: roll >= MINIMUM_ROLL, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: NO_SLOT });
        }
        if roll >= MINIMUM_ROLL {
            if defender == NO_SLOT {
                return Flow::Next;
            }
            let state = ctx.pos.board.state(defender);
            // (m37 round 11, class c) `None` only for the defender's unused Dwarfen Grit (a
            // special rule, category 9, never gained in play; entry::player_gate) or a bb2016
            // card property (injury::unfielded_props); the rest is asserted in the helper.
            let Some((injury, alternate)) = handle_chainsaw_modified(ctx, slot, defender, kind::CHAINSAW) else {
                debug_assert!(false, "handle_chainsaw_modified: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            hold_alternate(&mut ctx.pos, alternate);
            let context = DropCtx {
                injury,
                end_turn: turnover == chainsaw_turnover::ALL_AV_BREAKS,
                eligible_for_safe_pair_of_hands: true,
                requires_armour_break: true,
                already_dropped: state.is_some_and(|s| s.is_prone_or_stunned()),
                end_turn_without_knockdown: false,
            };
            if let Some(s) = state {
                ctx.pos.board.set_state(defender, s.change_selected_blitz_target(false));
            }
            fx.publish(ParamKey::DropPlayerContext, context.pack());
            return Flow::Next;
        }
        if !re_rolled {
            match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::CHAINSAW) {
                // (Not produced since m37.)
                Offer::Unknown => debug_assert!(false, "reroll::ask: Unknown"),
                Offer::Asked => return Flow::Continue,
                Offer::None => {}
            }
        }
    }
    kickback(ctx, fx, slot, turnover)
}

/// `causes_turn_over_chainsaw` with the option as [`chainsaw_turnover`].
pub const fn kickback_ends_turn(has_ball: bool, turnover: u8, armor_broken: bool) -> bool {
    if armor_broken {
        if turnover == chainsaw_turnover::NEVER {
            has_ball
        } else {
            true
        }
    } else {
        turnover == chainsaw_turnover::KICKBACK
    }
}

/// `backfire`: the chainsaw kicks back on the attacker.
fn kickback<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, slot: Slot, turnover: u8) -> Flow {
    let ball = has_ball(&ctx.pos, slot);
    // (m37 round 11, class c) As the chainsaw's: Dwarfen Grit or a card property only.
    let Some((injury, alternate)) = handle_chainsaw_modified(ctx, slot, slot, kind::CHAINSAW_KICKBACK) else {
        debug_assert!(false, "handle_chainsaw_modified: Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    hold_alternate(&mut ctx.pos, alternate);
    let context = DropCtx {
        injury,
        end_turn: kickback_ends_turn(ball, turnover, injury.armor_broken),
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: turnover == chainsaw_turnover::KICKBACK,
    };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
    Flow::Next
}

/// Old Pro's alternate result (`injury::handle_chainsaw_modified`) rides along with the context
/// to `StepHandleDropPlayerContext` in `Scalars::modified` (the index of its mode), as the
/// block's does.
///
/// (m37 r5, class a) The alternate's mode is DEFENDER (the chainsaw) or ATTACKER (the
/// kickback), both with an index. The engine keeps the alternate inside its context, so one
/// context's alternate never meets another's; the fast core's word is emptied by the context's
/// consumer (StepHandleDropPlayerContext, or StepSteadyFooting's success) in the sequence that
/// published it, before any later chainsaw attack (the second one of Maximum Carnage comes in
/// a new Block sequence, after the first one's context was taken). One still held is a debug
/// assertion and is replaced (it belongs to no live context).
fn hold_alternate(pos: &mut Position, alternate: Option<crate::injury::Injury>) {
    let Some(alt) = alternate else { return };
    let Some(i) = crate::injury::modified_index(alt.mode) else {
        debug_assert!(false, "BlockChainsaw: an alternate result of the mode {:?}", alt.mode);
        return;
    };
    #[cfg(not(test))]
    debug_assert!(pos.g.modified[i] == 0, "BlockChainsaw: an alternate result of an earlier context is still held");
    pos.g.modified[i] = alt.pack();
}

/// `handle_command`: a declined offer clears the source; the step runs again, on any other
/// command too (the engine's `_ => {}`).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let _ = reroll::answer(&mut e.p[RR], 0, a.kind);
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::UsingChainsaw => e.p[USING] = (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::Injury;
    use crate::pstate::{PState, BIT_SELECTED_BLITZ_TARGET, KNOCKED_OUT, PRONE, STANDING, STUNNED, UNKNOWN};
    use crate::rules::act;
    use crate::state::{stat, SkillSet};

    const ATT: u8 = 3;
    const DEF: u8 = 40;

    fn ctx(chainsaw: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        if chainsaw {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Chainsaw);
            pos.players[ATT as usize].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::BlockChainsaw);
        for (key, v) in [
            (ParamKey::GotoLabelOnSuccess, Label::DEFENDER_DROPPED as i32),
            (ParamKey::GotoLabelOnFailure, Label::ATTACKER_DROPPED as i32),
            (ParamKey::UsingChainsaw, using as i32),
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

    /// `no_chainsaw_skill_goes_next`, `not_using_chainsaw_goes_next`,
    /// `no_acting_player_returns_next`.
    #[test]
    fn a_block_that_is_no_chainsaw_attack_goes_on() {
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
        c.pos.players[DEF as usize].stats[stat::AV] = 9;
        c.pos.players[ATT as usize].stats[stat::AV] = 9;
        c.pos.board.set_coord(ATT, Coord::new(5, 5));
        c.pos.board.set_state(ATT, PState(STANDING));
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        c.pos.board.set_state(DEF, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn published(fx: &Fx, key: ParamKey) -> i32 {
        let Some(Param { key: k, v }) = fx.published(0) else { panic!("nothing published") };
        assert_eq!(k, key);
        assert!(fx.published(1).is_none());
        v
    }

    /// `successful_chainsaw_publishes_defender_drop_context`, `chainsaw_marks_skill_used`: a
    /// roll of 2 hits the defender (the chainsaw's 3 on the armour: 4 + 2 + 3 against 9), mode
    /// DEFENDER, the chainsaw user as attacker; his blitz-target bit is cleared; the skill is
    /// marked used. Armour that holds leaves a result without an injury.
    #[test]
    fn a_successful_chainsaw_hits_the_defender() {
        let mut c = fixed(&[2, 4, 2, 4, 5], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (DEF, ATT, kind::CHAINSAW));
        assert_eq!((d.injury.mode, d.injury.base, d.injury.armor_broken), (ApothecaryMode::Defender, KNOCKED_OUT, true));
        assert!(d.requires_armour_break && d.eligible_for_safe_pair_of_hands && !d.end_turn && !d.already_dropped);
        assert!(!c.pos.board.state(DEF).unwrap().is_selected_blitz_target());
        assert!(c.pos.acting.used_skills.has(SkillId::Chainsaw));
        assert_eq!(Injury::unpack(d.injury.pack()), Some(d.injury));

        let mut c = fixed(&[2, 1, 2], 0);
        c.pos.board.set_state(DEF, PState(PRONE));
        c.pos.g.chainsaw_turnover = chainsaw_turnover::ALL_AV_BREAKS;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.base, d.injury.armor_broken), (UNKNOWN, false));
        assert!(d.already_dropped && d.end_turn);
    }

    /// A Ball & Chain defender (`placedProneCausesInjuryRoll`, `convertStunToKO`): the chainsaw's
    /// type does not place a failed armour prone (`failed_armour_places_prone` false, so
    /// `handle_injury` does not break his armour first): he rolls his armour with the chainsaw's
    /// 3 (4 + 3 + 3 against 9, broken); the injury roll's stun (3 + 4) becomes a knock-out and a
    /// knocked-out Ball & Chain player gets no apothecary (`evaluate_injury_context`, :205-237).
    /// Armour that holds (1 + 2 + 3) is a result without an injury.
    #[test]
    fn a_chainsaw_on_a_ball_and_chain_defender_rolls_his_armour() {
        let mut c = fixed(&[2, 4, 3, 3, 4], 0);
        let mut s = SkillSet::EMPTY;
        s.insert(SkillId::BallAndChain);
        c.pos.players[DEF as usize].set_skills(s);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.defender, d.injury.base, d.injury.armor_broken), (DEF, KNOCKED_OUT, true));
        assert!(!d.injury.request);
        assert_eq!(c.dice.1, 5);
        let mut c = fixed(&[2, 1, 2], 0);
        c.pos.players[DEF as usize].set_skills(s);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.base, d.injury.armor_broken), (UNKNOWN, false));
    }

    /// (m37 r12) The class-c sites behind `handle_chainsaw_modified`: an unused Dwarfen Grit on
    /// the sawn defender (the hit) or on the chainsaw user (the kickback) is refused at entry
    /// (`entry::class_c`), asserted at the site.
    #[test]
    fn a_chainsaw_on_dwarfen_grit_is_refused_at_entry() {
        const HIT: &[i32] = &[2, 4, 3, 3, 4, 4, 4];
        const KICKBACK: &[i32] = &[1, 4, 3, 3, 4, 4, 4];
        for (rolls, grit) in [(HIT, DEF), (KICKBACK, ATT)] {
            let mut c = fixed(rolls, 0);
            let mut s = *c.pos.players[grit as usize].skills();
            s.insert(SkillId::DwarfenGrit);
            c.pos.players[grit as usize].set_skills(s);
            assert_eq!(crate::entry::class_c(&c.pos), Some("Dwarfen Grit"));
            crate::entry::assert_refused_at_entry(Flow::Unported, || start(&mut c, &mut step(true), &mut Box::new(Fx::new())));
        }
    }

    /// `failed_chainsaw_kicks_back_on_attacker`: a roll of 1 with no re-roll: the kickback on
    /// the attacker, mode ATTACKER, himself the attacker, the steady-footing context with the
    /// default option's turnover (armour held: END_TURN without a knock-down; broken: the end
    /// of the turn).
    #[test]
    fn a_failed_chainsaw_kicks_back() {
        let mut c = fixed(&[1, 2, 2], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.mode, d.injury.kind), (ATT, ATT, ApothecaryMode::Attacker, kind::CHAINSAW_KICKBACK));
        assert_eq!((d.injury.base, d.injury.armor_broken), (UNKNOWN, false));
        assert!(d.end_turn && d.end_turn_without_knockdown && !d.requires_armour_break && d.eligible_for_safe_pair_of_hands);
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::ATTACKER_DROPPED));

        let mut c = fixed(&[1, 4, 3, 3, 4], 0);
        c.pos.g.chainsaw_turnover = chainsaw_turnover::NEVER;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert_eq!((d.injury.base, d.injury.armor_broken), (STUNNED, true));
        assert!(!d.end_turn && !d.end_turn_without_knockdown);
        assert!(kickback_ends_turn(true, chainsaw_turnover::NEVER, true));
        assert!(kickback_ends_turn(false, chainsaw_turnover::ALL_AV_BREAKS, true));
        assert!(!kickback_ends_turn(true, chainsaw_turnover::ALL_AV_BREAKS, false));
    }

    /// `accepting_reroll_offer_rerolls_chainsaw`, `declining_reroll_offer_kicks_back`: a failed
    /// first roll with a team re-roll waits with the source recorded; accepted, the team
    /// re-roll is spent and the roll made again; declined, the kickback without a new roll.
    #[test]
    fn the_re_roll_offer_is_answered() {
        let mut c = fixed(&[1, 3, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::CHAINSAW);
        assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.turn[0].rerolls, 0);
        assert_eq!(DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap().injury.defender, DEF);
        // Another command runs the step again as it stands (the engine's `_ => {}`): the
        // recorded team re-roll is used, as on the accept.
        let mut c = fixed(&[1, 3, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.turn[0].rerolls, 0);

        let mut c = fixed(&[1, 2, 2], 1);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 3));
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert_eq!(d.injury.defender, ATT);
    }

    /// Old Pro (`injury::handle_chainsaw_modified`, 12-26): on the defender's armour that held
    /// (2 + 2 + 3 against 9), the lower die made a 6 would break it, so it is rolled again (a 5:
    /// broken, the alternate's injury 4 + 5, knocked out); the alternate waits in
    /// `Scalars::modified` (index 0) with the original in the context. On the kickback's armour
    /// that broke (4 + 3 + 3), the higher die made a 1 would hold it: rolled again (a 2, held);
    /// the original's injury 3 + 3; the alternate in index 1.
    #[test]
    fn old_pro_rolls_an_armour_die_again() {
        use crate::enums::TurnMode;
        let with_old_pro = |rolls| {
            let mut c = fixed(rolls, 0);
            let mut skills = SkillSet::EMPTY;
            for s in [SkillId::Chainsaw, SkillId::OldPro, SkillId::Pro] {
                skills.insert(s);
            }
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.g.turn_mode = TurnMode::Regular;
            c
        };
        let mut c = with_old_pro(&[2, 2, 2, 5, 4, 5]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 6);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.base, d.injury.armor_broken), (UNKNOWN, false));
        let alt = Injury::unpack(c.pos.g.modified[0]).unwrap();
        assert_eq!((alt.base, alt.armor_broken, alt.defender, alt.kind), (KNOCKED_OUT, true, DEF, kind::CHAINSAW));
        assert_eq!(c.pos.g.modified[1], 0);
        // (m37 r5, class a) A word still held from an earlier context (none can be: its
        // consumer empties it) is replaced.
        let mut c = with_old_pro(&[2, 2, 2, 5, 4, 5]);
        c.pos.g.modified[0] = 12345;
        assert_eq!(start(&mut c, &mut step(true), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(Injury::unpack(c.pos.g.modified[0]).unwrap().kind, kind::CHAINSAW);

        // (Pro offers the re-roll of the failed chainsaw roll: declined.)
        let mut c = with_old_pro(&[1, 4, 3, 2, 3, 3]);
        let mut e = step(true);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 6);
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert_eq!((d.injury.base, d.injury.armor_broken, d.injury.kind), (STUNNED, true, kind::CHAINSAW_KICKBACK));
        let alt = Injury::unpack(c.pos.g.modified[1]).unwrap();
        assert_eq!((alt.base, alt.armor_broken, alt.defender, alt.mode), (UNKNOWN, false, ATT, ApothecaryMode::Attacker));
        assert_eq!(c.pos.g.modified[0], 0);
    }

    /// step_block_chainsaw.rs: `grantsSppFromSpecialActionsCas` selects `InjuryTypeChainsawForSpp`
    /// (`injury_type_chainsaw_for_spp.rs`: the chainsaw's rolls, no modification lists it but
    /// Dwarfen Grit): the attacker's Old Pro is not asked; the result is the plain chainsaw's.
    #[test]
    fn an_spp_granting_attacker_saws_for_spp_without_old_pro() {
        let mut c = fixed(&[2, 4, 2, 4, 5], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        skills.insert(SkillId::ViolentInnovator);
        skills.insert(SkillId::OldPro);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (DEF, ATT, kind::CHAINSAW));
        assert_eq!((d.injury.base, d.injury.armor_broken, c.dice.1), (KNOCKED_OUT, true, 5));
        assert!(c.pos.g.modified.iter().all(|w| *w == 0));
    }

    /// (m37 r5, class a) Other labels, which no sequence gives, are a debug assertion (off in
    /// the unit tests): the attack goes on.
    #[test]
    fn other_labels_go_on() {
        let mut c = ctx(true);
        let mut e = step(true);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_BLOCKING as i32 });
        assert_ne!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// (m37 round 8) An option value the steps do not name ("kickbackOnly", "always", ...) is
    /// none of the three (`causes_turn_over_chainsaw`): a broken armour on the defender does not
    /// end the turn; the kickback ends it only with the armour broken, and without the
    /// knock-down's END_TURN.
    #[test]
    fn an_unnamed_chainsaw_option_is_none_of_the_three() {
        let mut c = fixed(&[2, 4, 2, 4, 5], 0);
        c.pos.g.chainsaw_turnover = chainsaw_turnover::OTHER;
        assert!(crate::entry::class_c(&c.pos).is_none());
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let d = DropCtx::unpack(published(&fx, ParamKey::DropPlayerContext)).unwrap();
        assert!(d.injury.armor_broken && !d.end_turn);

        let mut c = fixed(&[1, 2, 2], 0);
        c.pos.g.chainsaw_turnover = chainsaw_turnover::OTHER;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert!(!d.injury.armor_broken && !d.end_turn && !d.end_turn_without_knockdown);

        let mut c = fixed(&[1, 4, 3, 3, 4], 0);
        c.pos.g.chainsaw_turnover = chainsaw_turnover::OTHER;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(true), &mut fx), Flow::Next);
        let Some(Sfc::Drop(d)) = Sfc::unpack(published(&fx, ParamKey::SteadyFootingContext)) else { panic!("no context") };
        assert!(d.injury.armor_broken && d.end_turn && !d.end_turn_without_knockdown);
    }
}
