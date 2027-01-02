//! bb2025 `StepChomp`: `ffb-engine/src/step/bb2025/block/step_chomp.rs`, in full.
//!
//! A block that is no chomp (no acting player, no skill that pins players, USING_CHOMP false, or
//! a player who is standing up outside a blitz: CHOMP_AFTER_STAND_UP_IN_BLITZ is on at the
//! newest revision): the next step. A chomp always ends at the step's label:
//!
//! 1. the re-roll answer (`reroll::answered`, the re-rolled action CHOMP): declined, or a source
//!    that does not work, is a failed chomp without a new roll;
//! 2. the roll: one d6, 3 or more. A success: the defender is chomped (`Board::add_chomp`; with
//!    no defender nothing is added). A failed first roll: the re-roll offer (`reroll::ask`: the
//!    step waits with the team re-roll as source, whatever the offer named, as the engine
//!    does); without one, like a failed re-roll, nothing happens.
//!
//! Unported: an offer `reroll::offer` does not decide; a source the re-roll use does not decide;
//! a chomp the board's set has no room for ([`crate::board::CHOMPS`]); a command other than the
//! two re-roll answers. The report and the sound are not carried.
//!
//! Payload: `using_chomp`, the label, the re-roll state ([`RR`], `reroll` convention, shift 0).

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::Field;

pub const USING: usize = 0;
pub const GOTO_ON_END: usize = 1;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::flag("usingChomp", USING),
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    reroll::action_field(RR, 0),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `StepChomp`'s `minimum_roll`.
const MINIMUM_ROLL: i32 = 3;

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || !ctx.pos.players[slot as usize].has_prop(prop::CAN_PIN_PLAYERS) || e.p[USING] == 0 {
        return Flow::Next;
    }
    // CHOMP_AFTER_STAND_UP_IN_BLITZ: a player who stood up may chomp during a blitz.
    let standing_up = ctx.pos.acting.flag(ap::STANDING_UP) && !crate::steps::pushback::is_blitzing(ctx.pos.acting.action);
    if standing_up {
        return Flow::Next;
    }
    let end = Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    let re_rolled = match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, action::CHOMP) {
        // (a): Unknown is never produced since m37 (`use_source_of` is total).
        r @ (Answered::Failed | Answered::Unknown) => {
            debug_assert!(r != Answered::Unknown, "an undecided re-roll");
            return end;
        }
        Answered::ReRoll => true,
        Answered::First => false,
    };
    let defender = ctx.pos.g.defender;
    // The room for the chomp, before the die: a chomp the set cannot hold is handed back.
    if defender != NO_SLOT && !ctx.pos.board.chomp_fits(slot, defender) {
        return Flow::Unported;
    }
    let roll = ctx.dice.d6(RollKind::Other);
    // `ReportChompRoll(attacker, successful, roll, 3, re_rolled, attacker, defender or "")`.
    if D::RECORDS {
        use crate::report::{Rep, SkillRollId};
        ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Chomp, slot, ok: roll >= MINIMUM_ROLL, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: defender });
    }
    if roll >= MINIMUM_ROLL {
        if defender != NO_SLOT {
            // (F17.1) The order of the chomper's list, for the order of his ChompRemoved.
            if D::RECORDS && !ctx.pos.board.holds(slot, defender) {
                ctx.dice.report(crate::report::Rep::ChompAdded { chomper: slot, chompee: defender });
            }
            ctx.pos.board.add_chomp(slot, defender);
        }
        return end;
    }
    if re_rolled {
        return end;
    }
    match reroll::ask_shown(&ctx.pos, &mut ctx.dice, &mut e.p[RR], 0, action::CHOMP) {
        Offer::Asked => Flow::Continue,
        o => {
            debug_assert!(o == Offer::None, "reroll::ask is total since m37");
            end
        }
    }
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
        ParamKey::UsingChomp => e.p[USING] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{PlayerAction, SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::rules::act;
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 3;
    const DEF: u8 = 40;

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

    fn ctx(mouth: bool, rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Chomp);
        pos.g.defender = DEF;
        pos.turn[0].rerolls = rerolls;
        if mouth {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::MonstrousMouth);
            pos.players[ATT as usize].set_skills(skills);
        }
        for (s, c) in [(ATT, Coord::new(5, 5)), (DEF, Coord::new(6, 5))] {
            pos.board.set_coord(s, c);
            pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
        }
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn step(using: bool) -> Entry {
        let mut e = Entry::new(StepId::Chomp);
        for (key, v) in [(ParamKey::UsingChomp, using as i32), (ParamKey::GotoLabelOnEnd, Label::END_BLOCKING as i32)] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> Flow {
        start(c, e, &mut Box::new(Fx::new()))
    }

    const END: Flow = Flow::Goto(Label::END_BLOCKING);

    /// `not_using_chomp_goes_next`, `no_skill_goes_next`, `json_round_trip` (the payload);
    /// n417 `a_standing_up_player_chomps_only_in_a_blitz` (CHOMP_AFTER_STAND_UP_IN_BLITZ on).
    #[test]
    fn a_block_that_is_no_chomp_goes_on() {
        assert_eq!(run(&mut ctx(false, &[], 0), &mut step(true)), Flow::Next);
        assert_eq!(run(&mut ctx(true, &[], 0), &mut step(false)), Flow::Next);
        let mut c = ctx(true, &[], 0);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        let mut c = ctx(true, &[], 0);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        assert_eq!(run(&mut c, &mut step(true)), Flow::Next);
        let mut c = ctx(true, &[3], 0);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        assert_eq!(run(&mut c, &mut step(true)), END);
        assert!(c.pos.board.holds(ATT, DEF));
        assert_eq!(step(true).p[..2], [1, Label::END_BLOCKING as i16]);
    }

    /// `successful_chomp_adds_chomp_and_goes_to_label`: a 3 chomps the defender (his chomped
    /// bit set) and ends at the label.
    #[test]
    fn a_successful_chomp_pins_the_defender() {
        let mut c = ctx(true, &[3], 0);
        assert_eq!(run(&mut c, &mut step(true)), END);
        assert_eq!((c.dice.1, c.pos.board.chomps()), (1, &[(ATT as u16) << 8 | DEF as u16][..]));
        assert!(c.pos.board.state(DEF).unwrap().is_chomped());
        // With no defender nothing is chomped.
        let mut c = ctx(true, &[6], 0);
        c.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut c, &mut step(true)), END);
        assert!(c.pos.board.chomps().is_empty());
    }

    /// `failed_chomp_without_reroll_goes_to_label`, `failed_chomp_asks_for_reroll`, the
    /// re-roll answers: a 2 without a team re-roll ends at the label; with one the step waits
    /// with the source TRR; accepted, the re-roll is spent and the die rolled again; declined,
    /// nothing is spent and no die rolled; a failed re-roll ends at the label.
    #[test]
    fn a_failed_chomp_is_offered_a_re_roll() {
        let mut c = ctx(true, &[2], 0);
        assert_eq!(run(&mut c, &mut step(true)), END);
        assert!(c.pos.board.chomps().is_empty());

        let mut c = ctx(true, &[2, 4], 1);
        let mut e = step(true);
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (action::CHOMP, reroll::source::TEAM));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), END);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
        assert!(c.pos.board.holds(ATT, DEF));

        let mut c = ctx(true, &[2], 1);
        let mut e = step(true);
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), END);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 1));

        let mut c = ctx(true, &[2, 1], 1);
        let mut e = step(true);
        assert_eq!(run(&mut c, &mut e), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), END);
        assert!(c.pos.board.chomps().is_empty());
        // Any other command is not held.
        let mut e = step(true);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    /// A chomp the board's set has no room for is handed back before the die.
    #[test]
    fn a_chomp_without_room_is_unported() {
        let mut c = ctx(true, &[3], 0);
        for s in 0..crate::board::CHOMPS as u8 {
            assert!(c.pos.board.add_chomp(50, 10 + s));
        }
        assert_eq!(run(&mut c, &mut step(true)), Flow::Unported);
        assert_eq!(c.dice.1, 0);
    }
}
