//! `StepEjectPlayer`: `ffb-engine/src/step/mixed/foul/step_eject_player.rs` with the bb2025
//! hook `skill_behaviour/bb2025/sneaky_git_behaviour.rs` `SneakyGitEjectPlayerModifier`.
//!
//! Ported: the acting player is BANNED unless the argue succeeded or he is a casualty (a Sneaky
//! Git under the option SNEAKY_GIT_BAN_TO_KO is KNOCKED_OUT instead, in every case), goes to
//! his box, the boxes are re-packed and the state-dependent properties updated; END_TURN; a
//! fouler that had the ball: the next step with the ball to scatter, else the end label.
//!
//! Recorded for the host carry (F17.2 W2): the send-to-box reason, turn and half. Not carried:
//! the ejection event.
//!
//! Unported: what `kickoff::update_player_state_dependent_properties` does not hold.
//!
//! Payload: the end label; FOULER_HAS_BALL and ARGUE_THE_CALL_SUCCESSFUL (value + 1 in two
//! bits each, 0 = not set) and OFFICIOUS_REF (it changes the reason only).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::BANNED;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
pub const STATE: usize = 1;

/// `fouler_has_ball` in `STATE`: value + 1, 0 = none.
pub const HAS_BALL_SHIFT: u8 = 0;
/// `argue_the_call_successful` in `STATE`: value + 1, 0 = none.
pub const ARGUE_SHIFT: u8 = 2;
pub const OFFICIOUS_SHIFT: u8 = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("foulerHasBall", STATE, FieldKind::Bool, 0).plus_one().packed(HAS_BALL_SHIFT, 2),
    Field::new("argueTheCallSuccessful", STATE, FieldKind::Bool, 0).plus_one().packed(ARGUE_SHIFT, 2),
    Field::bit("officiousRef", STATE, OFFICIOUS_SHIFT),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let argue_successful = (e.p[STATE] >> ARGUE_SHIFT) & 3 == 2;
    let fouler_has_ball = (e.p[STATE] >> HAS_BALL_SHIFT) & 3 == 2;
    if slot != NO_SLOT {
        // The hook: without a player state it does nothing.
        if let Some(state) = pos.board.state(slot) {
            let sent = if pos.players[slot as usize].has_skill(SkillId::SneakyGit) && pos.g.options & crate::state::opt::SNEAKY_GIT_BAN_TO_KO != 0 {
                // SNEAKY_GIT_BAN_TO_KO: knocked out, whatever the argue or a casualty.
                pos.board.set_state(slot, state.change_base(crate::pstate::KNOCKED_OUT));
                true
            } else if !argue_successful && !state.is_casualty() {
                pos.board.set_state(slot, state.change_base(BANNED));
                true
            } else {
                false
            };
            // (F17.2 W2) The send-to-box reason, turn and half of the player result (host carry).
            if D::RECORDS && sent {
                use crate::report::box_reason as r;
                let reason = if (e.p[STATE] >> OFFICIOUS_SHIFT) & 1 != 0 {
                    r::OFFICIOUS_REF
                } else if pos.g.original_bombardier == slot {
                    r::THREW_TWO_BOMBS
                } else {
                    r::FOUL_BAN
                };
                let turn = pos.turn[!pos.g.home_playing as usize].turn_nr;
                ctx.dice.report(crate::report::Rep::Res(crate::report::Res::SendToBox { slot, reason, turn, half: pos.g.half, clear_by: false }));
            }
        }
        super::end_turn::put_player_into_box(pos, slot);
    }
    pos.board.refresh_boxes();
    if !super::kickoff::update_player_state_dependent_properties(pos, &mut ctx.dice) {
        debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    fx.publish(ParamKey::EndTurn, 1);
    if fouler_has_ball {
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
        Flow::Next
    } else {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
    }
}

fn put(e: &mut Entry, shift: u8, bits: i16, v: i16) {
    e.p[STATE] = e.p[STATE] & !(bits << shift) | v << shift;
}

/// `set_parameter`: the end label is stored and passed on, the three others are consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => {
            e.p[GOTO_ON_END] = p.v as i16;
            Recv::Pass
        }
        ParamKey::FoulerHasBall => {
            put(e, HAS_BALL_SHIFT, 3, (p.v != 0) as i16 + 1);
            Recv::Consumed
        }
        ParamKey::ArgueTheCallSuccessful => {
            put(e, ARGUE_SHIFT, 3, (p.v != 0) as i16 + 1);
            Recv::Consumed
        }
        ParamKey::OfficiousRef => {
            put(e, OFFICIOUS_SHIFT, 1, (p.v != 0) as i16);
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path, BAN_HOME_X, BH_HOME_X};
    use crate::pstate::{PState, BADLY_HURT, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const FOULER: u8 = 2;

    fn ctx(state: u32) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = FOULER;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(state));
        c
    }

    fn entry(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(StepId::EjectPlayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_FOULING as i32 }), Recv::Pass);
        for (key, v) in params {
            assert_eq!(set_param(&mut e, &Param { key: *key, v: *v }), Recv::Consumed);
        }
        e
    }

    /// `always_publishes_end_turn`, `without_ball_gotos_label`,
    /// `sneaky_git_hook_actually_bans_the_fouler`, `puts_fouler_into_box_on_execute`.
    #[test]
    fn the_fouler_is_banned_and_boxed() {
        for params in [&[][..], &[(ParamKey::FoulerHasBall, 0), (ParamKey::ArgueTheCallSuccessful, 0)][..]] {
            let mut c = ctx(STANDING | BIT_ACTIVE);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(params), &mut fx), Flow::Goto(Label::END_FOULING));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
            assert!(fx.published(1).is_none());
            assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(BANNED));
            assert_eq!(c.pos.board.coord(FOULER), Coord::new(BAN_HOME_X, 0));
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// `with_ball_next_step_and_scatter`.
    #[test]
    fn a_fouler_with_the_ball_leaves_it_to_scatter() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(&[(ParamKey::FoulerHasBall, 1)]), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: catch_mode::SCATTER_BALL as i32 - 1 }));
    }

    /// `argue_the_call_successful_prevents_ban`; a casualty keeps his state and his box.
    #[test]
    fn a_won_argue_or_a_casualty_is_not_banned() {
        let mut c = ctx(STANDING | BIT_ACTIVE);
        let mut fx = Box::new(Fx::new());
        start(&mut c, &mut entry(&[(ParamKey::ArgueTheCallSuccessful, 1)]), &mut fx);
        assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(STANDING));
        assert_eq!(c.pos.board.coord(FOULER), Coord::new(5, 5));
        let mut c = ctx(BADLY_HURT);
        start(&mut c, &mut entry(&[]), &mut fx);
        assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(BADLY_HURT));
        assert_eq!(c.pos.board.coord(FOULER), Coord::new(BH_HOME_X, 0));
    }

    /// `officious_ref_param_is_consumed`; without an acting player only the turn ends.
    #[test]
    fn the_parameters_pack_and_nobody_is_ejected_without_a_fouler() {
        let e = entry(&[(ParamKey::FoulerHasBall, 0), (ParamKey::ArgueTheCallSuccessful, 1), (ParamKey::OfficiousRef, 1)]);
        assert_eq!(e.p[STATE], 1 | 2 << 2 | 1 << 4);
        let mut c = ctx(STANDING);
        c.pos.acting.slot = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(&[]), &mut fx), Flow::Goto(Label::END_FOULING));
        assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(STANDING));
    }

    /// sneaky_git_behaviour.rs `SneakyGitEjectPlayerModifier` (`sneaky_git_ban_to_ko_knocks_out`
    /// style): with SNEAKY_GIT_BAN_TO_KO a Sneaky Git is knocked out and goes to the KO box,
    /// even after a won argue; without the option he is banned; a fouler without the skill is
    /// banned with the option.
    #[test]
    fn ban_to_ko_knocks_a_sneaky_git_out() {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SneakyGit);
        let mut fx = Box::new(Fx::new());
        let mut c = ctx(STANDING);
        c.pos.players[FOULER as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut entry(&[]), &mut fx), Flow::Goto(Label::END_FOULING));
        assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(BANNED));
        for argue in [0, 1] {
            let mut c = ctx(STANDING | BIT_ACTIVE);
            c.pos.players[FOULER as usize].set_skills(skills);
            c.pos.g.options |= crate::state::opt::SNEAKY_GIT_BAN_TO_KO;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(&[(ParamKey::ArgueTheCallSuccessful, argue)]), &mut fx), Flow::Goto(Label::END_FOULING));
            assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(crate::pstate::KNOCKED_OUT));
            assert_eq!(c.pos.board.coord(FOULER), Coord::new(crate::geom::KO_HOME_X, 0));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        }
        let mut c = ctx(STANDING);
        c.pos.g.options |= crate::state::opt::SNEAKY_GIT_BAN_TO_KO;
        start(&mut c, &mut entry(&[]), &mut fx);
        assert_eq!(c.pos.board.state(FOULER).map(|s| s.base()), Some(BANNED));
    }
}
