//! `StepPro` (bb2020 and bb2025): `ffb-engine/src/step/mixed/step_pro.rs`, the PRO sequence
//! `StepHandleDropPlayerContext` pushes for a used Old Pro (12-26).
//!
//! In the engine's order: an answered offer first (the team re-roll, `use_reroll` for the
//! step's player): it worked, the used-Pro bit of his state is cleared; it did not, no Pro roll.
//! Then the Pro roll unless that failed: with Pro (`canRerollOncePerTurn`) not used this turn,
//! the used-Pro bit set and one d6, 3 or more; Pro is marked used either way. A failure that
//! was not re-rolled yet: the re-roll offer (`ask_for_reroll_if_available` for the acting
//! player, the action "Old Pro", the source "Team ReRoll"): the step waits; no offer, the next
//! step without SUCCESSFUL_PRO. Else SUCCESSFUL_PRO with the result, the next step.
//!
//! Unported: an offer `crate::reroll` does not decide, a team re-roll it does not decide, a
//! command other than the two re-roll answers.
//!
//! Payload: the player (slot + 1), the re-roll state (`reRolledAction` "Old Pro" in the low
//! five bits, `reRollSource` above them as the `reroll` convention).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, source, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const PLAYER: usize = 0;
/// The re-roll state: the action ([`OLD_PRO`]) in bits 0 to 4, the source above.
pub const RR: usize = 1;

/// The one `reRolledAction` of the step.
pub const OLD_PRO: i16 = 1;
const ACTION_MASK: i16 = 0x1f;

pub const FIELDS: &[Field] = &[
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("reRolledAction", RR, FieldKind::Names(&["Old Pro"]), 0).plus_one().packed(0, 5),
    reroll::source_field(RR, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `MINIMUM_PRO_ROLL` of the step's editions.
pub const MINIMUM_ROLL: i32 = 3;

/// The PLAYER_ID the pushing step gives the entry.
pub fn set_player(e: &mut Entry, slot: Slot) {
    e.p[PLAYER] = slot as i16 + 1;
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[PLAYER] <= 0 || e.p[PLAYER] as usize > SLOTS {
        return Flow::Next;
    }
    let slot = (e.p[PLAYER] - 1) as Slot;
    let pos = &mut ctx.pos;
    let Some(state) = pos.board.state(slot) else {
        // (a) The Pro step is pushed for a fielded player: he has a state.
        debug_assert!(false, "a Pro step for a player without a state");
        return Flow::Unported;
    };
    let re_rolled = e.p[RR] & ACTION_MASK == OLD_PRO;
    let mut do_roll = true;
    let mut successful = false;
    let src = reroll::source_of(e.p[RR], 0);
    if re_rolled && src != source::NONE {
        if src != source::TEAM {
            // (a) The step records the team re-roll as its only source.
            debug_assert!(false, "a Pro re-roll from another source");
            return Flow::Unported;
        }
        match reroll::use_team(pos, &mut ctx.dice, slot) {
            Some(true) => {
                let s = pos.board.state(slot).unwrap_or(state);
                pos.board.set_state(slot, s.change_used_pro(false));
            }
            // (a): `use_team` is total since m37.
            r @ (Some(false) | None) => {
                debug_assert!(r.is_some(), "use_team undecided");
                do_roll = false
            }
        }
    }
    if do_roll {
        let s = pos.board.state(slot).unwrap_or(state);
        if pos.players[slot as usize].has_prop(prop::CAN_REROLL_ONCE_PER_TURN) && !s.has_used_pro() {
            pos.board.set_state(slot, s.change_used_pro(true));
            let roll = ctx.dice.d6(RollKind::Other);
            successful = roll >= MINIMUM_ROLL;
            // `ReportReRoll(player, PRO, successful, roll)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::ReRoll { slot, source: crate::report::rr_src::PRO, ok: successful, roll: roll as i8 });
            }
        }
        reroll::mark_skill_used(pos, slot, SkillId::Pro);
    }
    if !successful && !re_rolled {
        if pos.acting.slot == NO_SLOT {
            // (a, m37 round 6) The step is pushed by StepHandleDropPlayerContext for a used Old
            // Pro only, an attacker's modification of a block, a chainsaw or a foul (and their
            // kickbacks): those run in the acting player's activation.
            debug_assert!(false, "a failed Pro roll without an acting player");
            return Flow::Unported;
        }
        match reroll::offer_with(pos, false) {
            Offer::Asked => {
                e.p[RR] = OLD_PRO;
                reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                if D::RECORDS {
                    crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                }
                return Flow::Continue;
            }
            // (a): Unknown is never produced since m37 (every offer is decided).
            o @ (Offer::None | Offer::Unknown) => {
                debug_assert!(o != Offer::Unknown, "an undecided offer");
                // (F17.1) No SUCCESSFUL_PRO: the modified context stays (the recorder's carry).
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::ProNotPublished);
                }
                return Flow::Next;
            }
        }
    }
    fx.publish(ParamKey::SuccessfulPro, successful as i32);
    Flow::Next
}

/// `handle_command`: a declined offer clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: PLAYER_ID.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::PlayerId {
        e.p[PLAYER] = if p.v >= 0 { p.v as i16 + 1 } else { 0 };
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::rules::act;
    use crate::state::{Position, SkillSet};

    const P: Slot = 3;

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

    fn ctx(rolls: &'static [i32], rerolls: i8) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = P;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Pro);
        pos.players[P as usize].set_skills(skills);
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        pos.turn[0].rerolls = rerolls;
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::Pro);
        set_player(&mut e, P);
        e
    }

    fn published(fx: &Fx) -> Option<i32> {
        fx.published(0).map(|p| {
            assert_eq!(p.key, ParamKey::SuccessfulPro);
            p.v
        })
    }

    /// `roll_4_or_more_publishes_successful_pro_true`, `minimum_pro_roll_is_three_not_four`,
    /// `used_pro_is_marked_true_regardless_of_roll_outcome`: a 3 succeeds, the used-Pro bit is
    /// set and Pro marked used.
    #[test]
    fn the_pro_roll_publishes_its_result() {
        let mut c = ctx(&[3], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), Some(1));
        assert!(c.pos.board.state(P).unwrap().has_used_pro());
        assert!(c.pos.acting.used_skills.has(SkillId::Pro));
    }

    /// A failed first roll without an offer goes on without SUCCESSFUL_PRO; with a team
    /// re-roll it waits ("Old Pro", "Team ReRoll"); accepted, the re-roll clears the used-Pro
    /// bit and Pro is rolled again; declined, no roll and SUCCESSFUL_PRO false.
    #[test]
    fn a_failed_pro_roll_offers_the_team_re_roll() {
        let mut c = ctx(&[2], 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(published(&fx), None);

        let mut c = ctx(&[2, 5], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[RR] & ACTION_MASK, reroll::source_of(e.p[RR], 0)), (OLD_PRO, source::TEAM));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((published(&fx), c.pos.turn[0].rerolls, c.dice.1), (Some(1), 0, 2));

        let mut c = ctx(&[2], 1);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((published(&fx), c.pos.turn[0].rerolls, c.dice.1), (Some(0), 1, 1));
    }

    /// `no_player_id_returns_next_step`, `set_parameter_player_id`.
    #[test]
    fn the_player_comes_from_player_id() {
        let mut c = ctx(&[], 0);
        let mut e = Entry::new(StepId::Pro);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerId, v: P as i32 }), Recv::Pass);
        assert_eq!(e.p[PLAYER], P as i16 + 1);
    }
}
