//! `StepFoulChainsaw`: `ffb-engine/src/step/mixed/foul/step_foul_chainsaw.rs`.
//!
//! Ported: the step of a fouler without an unused chainsaw, or of a foul that does not use
//! it: the next step. The chainsaw roll, in full:
//!
//! 1. the re-roll answer (`reroll::answered`, the re-rolled action CHAINSAW): declined, or a
//!    source that does not work, is the kickback without a new roll;
//! 2. one d6, 2 or more: USING_CHAINSAW true is published (`StepFoul` takes it), the next step;
//! 3. a failed first roll: no skill re-rolls the chainsaw (`find_skill_reroll_source` finds
//!    none), so the team re-roll offer (`reroll::ask`); else, like a failed re-roll, the
//!    kickback: `InjuryTypeChainsaw` on the fouler without an attacker, mode ATTACKER
//!    (`injury::handle_chainsaw`, kind CHAINSAW_FOUL_KICKBACK). The turn ends when he holds
//!    the ball (the ball on his square) or the armour broke and the option is not "never";
//!    armour that held with the option "kickback" publishes END_TURN first. Its drop-player
//!    context (CHAINSAW_KICKBACK_KNOCKS_DOWN: no armour break required; eligible for Safe
//!    Pair of Hands) goes to the label on failure. Then the next step.
//!
//! The fouler's Old Pro (m37 round 6): the kickback's alternate result
//! (`injury::handle_chainsaw_modified`) waits in `Scalars::modified` for
//! `StepHandleDropPlayerContext`, which asks the fouler (the acting player: no attacker) and,
//! with the skill used, plays it with `modifiedInjuryEndsTurn` true.
//!
//! Not carried: the chainsaw roll report, the sound.
//!
//! An option CHAINSAW_TURNOVER the steps do not name (`chainsaw_turnover::OTHER`, m37 round 8)
//! is none of the three: the armour broken ends the turn, no END_TURN for armour that held.
//!
//! Unported: a label on failure other than APOTHECARY_ATTACKER; an offer `reroll::offer` does not decide; an injury
//! `injury::handle_chainsaw_modified` does not hold; a command other than the two re-roll
//! answers.
//!
//! Payload: the label to go to on a failure, the chainsaw flag, the re-roll state ([`RR`],
//! `reroll` convention, shift 0).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey};
use crate::geom::Coord;
use crate::injury::{handle_chainsaw_modified, kind, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::chainsaw_turnover;
use crate::steps::block_chainsaw::MINIMUM_ROLL;
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;
pub const USING_CHAINSAW: usize = 1;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::flag("usingChainsaw", USING_CHAINSAW),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !ctx.pos.has_unused_prop(slot, prop::BLOCKS_LIKE_CHAINSAW) || e.p[USING_CHAINSAW] == 0 {
        return Flow::Next;
    }
    // (m37 round 8) `chainsaw_turnover::OTHER` is held: none of the three values.
    let turnover = ctx.pos.g.chainsaw_turnover;
    if Some(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8)) != kind::context_label(kind::CHAINSAW_FOUL_KICKBACK, ApothecaryMode::Attacker) {
        // (a) The foul sequence pushes the step with the kickback's context label.
        debug_assert!(false, "a foul chainsaw step without its failure label");
        return Flow::Unported;
    }
    let re_rolled = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::CHAINSAW) {
        Answered::Unknown => {
            // (a) Unknown is never produced since m37 (`use_source_of` is total).
            debug_assert!(false, "an undecided re-roll");
            return Flow::Unported;
        }
        Answered::Failed => None,
        Answered::ReRoll => Some(true),
        Answered::First => Some(false),
    };
    if let Some(re_rolled) = re_rolled {
        let roll = ctx.dice.d6(RollKind::Other);
        // `ReportChainsawRoll(acting, successful, roll, 2, reRolled, [], null)`.
        if D::RECORDS {
            use crate::report::{Rep, SkillRollId};
            ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Chainsaw, slot, ok: roll >= MINIMUM_ROLL, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: NO_SLOT });
        }
        if roll >= MINIMUM_ROLL {
            fx.publish(ParamKey::UsingChainsaw, 1);
            return Flow::Next;
        }
        if !re_rolled {
            match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::CHAINSAW) {
                // (a) Not produced since m37 (`reroll::ask` decides every offer).
                Offer::Unknown => {
                    debug_assert!(false, "reroll::ask: Unknown");
                    return Flow::Unported;
                }
                Offer::Asked => return Flow::Continue,
                Offer::None => {}
            }
        }
    }
    // (m37 round 6) The fouler's Old Pro (Helmut Wulf) gives the kickback an alternate result
    // (`handle_chainsaw_modified`, no attacker: the modification is the fouler's), which the
    // drop-player context offers (`StepHandleDropPlayerContext`, `modifiedInjuryEndsTurn` true).
    let Some((injury, alternate)) = handle_chainsaw_modified(ctx, NO_SLOT, slot, kind::CHAINSAW_FOUL_KICKBACK) else {
        // (c) `handle_chainsaw_modified` refuses only Ghostly Flames and the defender properties
        // that the entry refuses.
        debug_assert!(false, "Ghostly Flames and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    if let Some(alt) = alternate {
        #[cfg(not(test))]
        debug_assert!(ctx.pos.g.modified[1] == 0, "FoulChainsaw: an alternate result of an earlier context is still held");
        ctx.pos.g.modified[1] = alt.pack();
    }
    let c = ctx.pos.board.coord(slot);
    let has_ball = c != Coord::NONE && ctx.pos.g.ball == c;
    let end_turn = has_ball || (injury.armor_broken && turnover != chainsaw_turnover::NEVER);
    if !injury.armor_broken && turnover == chainsaw_turnover::KICKBACK {
        fx.publish(ParamKey::EndTurn, 1);
    }
    let context = DropCtx {
        injury,
        end_turn,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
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
        ParamKey::UsingChainsaw => e.p[USING_CHAINSAW] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, STANDING, STUNNED, UNKNOWN};
    use crate::rules::act;
    use crate::state::{stat, Position, SkillSet};

    const FOULER: u8 = 4;

    /// `set_parameter_using_chainsaw_accepted`, `set_parameter_goto_label_accepted`; without a
    /// chainsaw in use the step goes on.
    #[test]
    fn a_foul_without_the_chainsaw_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::FoulChainsaw);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::APOTHECARY_ATTACKER as i32 }), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::APOTHECARY_ATTACKER as i16);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.slot = FOULER;
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        c.pos.players[FOULER as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Pass);
        c.pos.used[FOULER as usize].insert(SkillId::Chainsaw);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }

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

    fn fixed(rolls: &'static [i32], rerolls: i8) -> (Ctx<Fixed>, Entry) {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = FOULER;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        pos.players[FOULER as usize].set_skills(skills);
        pos.players[FOULER as usize].stats[stat::AV] = 9;
        pos.board.set_coord(FOULER, Coord::new(5, 5));
        pos.board.set_state(FOULER, PState(STANDING));
        pos.turn[0].rerolls = rerolls;
        let mut e = Entry::new(StepId::FoulChainsaw);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::APOTHECARY_ATTACKER as i32 });
        set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 });
        (Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }, e)
    }

    /// `successful_chainsaw_roll_publishes_using_chainsaw`: a roll of 2 publishes
    /// USING_CHAINSAW true and goes on.
    #[test]
    fn a_successful_roll_hands_the_chainsaw_on() {
        let (mut c, mut e) = fixed(&[2], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::UsingChainsaw, v: 1 }));
        assert!(fx.published(1).is_none());
    }

    /// `failed_chainsaw_kickback_without_armour_break_ends_turn_under_kickback`,
    /// `failed_chainsaw_kickback_breaking_armour_ends_turn`: a roll of 1 without a re-roll: the
    /// fouler's own injury without an attacker, mode ATTACKER; armour held with the default
    /// option publishes END_TURN before the context; broken armour ends the turn in the
    /// context.
    #[test]
    fn a_failed_roll_kicks_back() {
        let (mut c, mut e) = fixed(&[1, 2, 2], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(1) else { panic!("no context") };
        let d = DropCtx::unpack(v).unwrap();
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.mode), (FOULER, NO_SLOT, ApothecaryMode::Attacker));
        assert_eq!((d.injury.kind, d.injury.base, d.injury.armor_broken), (kind::CHAINSAW_FOUL_KICKBACK, UNKNOWN, false));
        assert!(!d.end_turn && !d.requires_armour_break && d.eligible_for_safe_pair_of_hands);
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), Some(Label::APOTHECARY_ATTACKER));

        let (mut c, mut e) = fixed(&[1, 4, 3, 3, 4], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        let d = DropCtx::unpack(v).unwrap();
        assert_eq!((d.injury.base, d.injury.armor_broken, d.end_turn), (STUNNED, true, true));
    }

    /// (m37 round 6) The fouler's Old Pro (Helmut Wulf: Chainsaw, Pro, Old Pro) on his kickback:
    /// the failed roll's Pro offer declined, the armour broke (3 + 4 + 3 against 9) on a
    /// self-inflicted injury, the higher die made a 1 would hold it, so it is rolled again (2:
    /// held) into the alternate result, which waits in `Scalars::modified` (the mode ATTACKER)
    /// for the drop-player context; the original's injury roll (3 + 3: stunned) goes out in the
    /// context.
    #[test]
    fn the_fouler_s_old_pro_gives_the_kickback_an_alternate() {
        let (mut c, mut e) = fixed(&[1, 3, 4, 2, 3, 3], 0);
        let mut skills = SkillSet::EMPTY;
        for k in [SkillId::Chainsaw, SkillId::Pro, SkillId::OldPro] {
            skills.insert(k);
        }
        c.pos.players[FOULER as usize].set_skills(skills);
        c.pos.g.turn_mode = crate::enums::TurnMode::Regular;
        assert_eq!(crate::reroll::pro_available(&c.pos, FOULER), Some(true));
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
        let d = DropCtx::unpack(v).unwrap();
        assert_eq!((d.injury.kind, d.injury.base, d.injury.armor_broken, d.end_turn), (kind::CHAINSAW_FOUL_KICKBACK, STUNNED, true, true));
        let alt = crate::injury::Injury::unpack(c.pos.g.modified[1]).unwrap();
        assert_eq!((alt.defender, alt.attacker, alt.kind, alt.base, alt.armor_broken), (FOULER, NO_SLOT, kind::CHAINSAW_FOUL_KICKBACK, UNKNOWN, false));
        assert_eq!(c.pos.g.modified[0], 0);
        assert_eq!(c.dice.1, 6);
        // The context's `modifiedInjuryEndsTurn` is true (`StepFoulChainsaw`).
        assert!(crate::steps::handle_drop_player_context::modified_injury_ends_turn(&d, &alt));
    }

    /// `reroll_offered_after_failed_roll`, `declined_reroll_kicks_back`: a failed first roll
    /// with a team re-roll waits; declined, the kickback without a new roll; accepted, the
    /// team re-roll is spent and the roll made again.
    #[test]
    fn the_re_roll_offer_is_answered() {
        let (mut c, mut e) = fixed(&[1, 2, 2], 1);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), action::CHAINSAW);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 3));

        let (mut c, mut e) = fixed(&[1, 5], 1);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.turn[0].rerolls, 0);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::UsingChainsaw, v: 1 }));
    }
}
