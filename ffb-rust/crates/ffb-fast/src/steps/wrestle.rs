//! `StepWrestle`: `ffb-engine/src/step/action/block/step_wrestle.rs` with the hook of
//! `skill_behaviour/bb2025/wrestle_behaviour.rs`.
//!
//! Ported: the whole hook. The attacker with Wrestle is asked first; when he has none or
//! says no, the defender with Wrestle is asked, if he had tackle zones before the block and
//! no blitzing Juggernaut cancels it (`act::USE_SKILL` answers both). When one of them uses
//! it, REVERT_END_TURN goes out for an attacker with the ball and both players are placed
//! prone (`injury::drop_player`), the defender first.
//!
//! A Ball and Chain player takes his own injury instead of going prone (`drop_player`); a Ball
//! and Chain defender then takes a second one with the attacker as its attacker
//! (`injury::handle_ball_and_chain_hit`, kind BALL_AND_CHAIN_HIT), after the attacker's drop.
//!
//! Unported: a Ball and Chain player whose injury `injury::handle_ball_and_chain` does not
//! hold, any command but the skill-use answer.
//!
//! Payload: the old defender state (`PlayerState` id) and the two answers (value + 1, 0 = not
//! asked). Nothing is consumed.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey, PlayerAction, SkillId};
use crate::injury::handle_ball_and_chain_hit;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::PState;
use crate::rules::{act, Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `using_wrestle_attacker`: value + 1, 0 = none.
pub const USING_ATTACKER: usize = 1;
/// `using_wrestle_defender`: value + 1, 0 = none.
pub const USING_DEFENDER: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::new("playerStateOld", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::flag("usingWrestleAttacker", USING_ATTACKER).plus_one(),
    Field::flag("usingWrestleDefender", USING_DEFENDER).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`, the hook `wrestle_behaviour::execute`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return Flow::Next;
    }
    let defender = pos.g.defender;
    let has = |pos: &Position, slot| slot != NO_SLOT && pos.players[slot as usize].has_skill(SkillId::Wrestle);
    // The attacker is asked first.
    if e.p[USING_ATTACKER] == 0 {
        if has(pos, attacker) {
            // `DialogSkillUseParameter(attacker, Wrestle, 0)`, no timer stop.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
            }
            return Flow::Continue;
        }
        e.p[USING_ATTACKER] = 1;
    }
    // Then the defender, when the attacker said no, he had tackle zones before the block and
    // no blitzer's skill cancels Wrestle (Juggernaut).
    if e.p[USING_DEFENDER] == 0 {
        let defender_has = has(pos, defender);
        let old = e.p[OLD_DEFENDER_STATE];
        let can_use = defender_has && old != 0 && PState::from_word(old).has_tacklezones();
        let prevented = pos.acting.action == Some(PlayerAction::Blitz)
            && defender_has
            && pos.players[attacker as usize].has_prop(prop::CANCELS_CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN);
        if e.p[USING_ATTACKER] == 1 && can_use && !prevented {
            // `DialogSkillUseParameter(defender, Wrestle, 0)`, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
            }
            return Flow::Continue;
        }
        // `ReportSkillUse(attacker, the cancelling skill, true, CANCEL_WRESTLE)`.
        if D::RECORDS && prevented {
            let a = &pos.players[attacker as usize];
            let cancel = SkillId::ALL.iter().copied().find(|s| a.has_skill(*s) && crate::props::skill_props(*s).has(prop::CANCELS_CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN));
            if let Some(skill) = cancel {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: attacker, skill, used: true, use_: crate::report::su::CANCEL_WRESTLE, null_skill: false });
            }
        }
        e.p[USING_DEFENDER] = 1;
    }
    let pos = &mut ctx.pos;
    // `performWrestle`'s reports: who brings the other down; else a defender without tackle
    // zones names his Wrestle, or nobody used it (`ReportSkillUse(null, Wrestle, false, null)`).
    if D::RECORDS {
        use crate::report::{su, Rep};
        let (by_attacker, by_defender) = (e.p[USING_ATTACKER] == 2, e.p[USING_DEFENDER] == 2);
        let rep = if by_attacker || by_defender {
            let who = if by_attacker { attacker } else { defender };
            (who != NO_SLOT).then_some(Rep::SkillUse { slot: who, skill: SkillId::Wrestle, used: true, use_: su::BRING_DOWN_OPPONENT, null_skill: false })
        } else {
            let old = e.p[OLD_DEFENDER_STATE];
            let defender_tz = old == 0 || PState::from_word(old).has_tacklezones();
            let defender_has = has(pos, defender);
            if !defender_tz && defender_has {
                Some(Rep::SkillUse { slot: defender, skill: SkillId::Wrestle, used: false, use_: su::NO_TACKLEZONE, null_skill: false })
            } else if has(pos, attacker) || defender_has {
                Some(Rep::SkillUse { slot: NO_SLOT, skill: SkillId::Wrestle, used: false, use_: su::NONE, null_skill: false })
            } else {
                None
            }
        };
        if let Some(r) = rep {
            ctx.dice.report(r);
        }
    }
    let pos = &mut ctx.pos;
    if e.p[USING_ATTACKER] != 2 && e.p[USING_DEFENDER] != 2 {
        return Flow::Next;
    }
    // `performWrestle`: REVERT_END_TURN for an attacker with the ball, then both players are
    // placed prone, the defender first (`drop_both`; a Ball and Chain player takes his own
    // injury instead). A Ball and Chain defender (still on his square) then gets a second
    // injury of his type with the attacker as its attacker (`handle_ball_and_chain_hit`).
    if has_ball(pos, attacker) {
        fx.publish(ParamKey::RevertEndTurn, 1);
    }
    if defender != NO_SLOT {
        super::drop_held(ctx, fx, defender, true, ApothecaryMode::Defender);
    }
    super::drop_held(ctx, fx, attacker, true, ApothecaryMode::Attacker);
    if defender != NO_SLOT
        && ctx.pos.players[defender as usize].has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL)
        && ctx.pos.board.coord(defender) != crate::geom::Coord::NONE
    {
        // (m37 r6, class a) `handle_ball_and_chain_hit` answers `None` only for a slot off the
        // board; both players are on it.
        match handle_ball_and_chain_hit(ctx, attacker, defender) {
            Some(injury) => fx.publish(ParamKey::InjuryResult, injury.pack()),
            None => debug_assert!(false, "handle_ball_and_chain_hit of a player off the board"),
        }
    }
    Flow::Next
}

/// `handle_command`: a skill-use answer is the attacker's while he has none, else the
/// defender's (`record_answer`); then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::USE_SKILL {
        // The engine runs the step again on any command; the others are not held.
        return Flow::Unported;
    }
    let at = if e.p[USING_ATTACKER] == 0 { USING_ATTACKER } else { USING_DEFENDER };
    e.p[at] = (a.a != 0) as i16 + 1;
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::OldDefenderState {
        match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        }
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::{Position, SkillSet};

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::Wrestle), &mut fx);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        flow
    }

    /// `no_wrestle_skill_goes_next`, `no_acting_player_goes_next`.
    #[test]
    fn without_wrestle_nobody_is_asked() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        c.pos.g.defender = 40;
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// The attacker 3 on (5,5) blocks the defender 40 on (6,5); `who` have Wrestle.
    fn game(who: &[u8]) -> (Ctx<SeededDice>, Entry) {
        use crate::geom::Coord;
        use crate::pstate::{BIT_ACTIVE, STANDING};
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Block);
        c.pos.g.defender = 40;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.board.set_coord(40, Coord::new(6, 5));
        c.pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Wrestle);
        for slot in who {
            c.pos.players[*slot as usize].set_skills(skills);
        }
        let mut e = Entry::new(StepId::Wrestle);
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        (c, e)
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, yes: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, yes as i16, 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        assert_eq!(c.dice.calls, 0);
        (flow, out)
    }

    /// `attacker_with_wrestle_prompts`, `defender_with_wrestle_prompts`, the answers of
    /// `record_answer`, and `performWrestle`: both players prone.
    #[test]
    fn the_attacker_then_the_defender_is_asked() {
        use crate::pstate::PRONE;
        let (mut c, mut e) = game(&[3, 40]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (0, 0));
        // The attacker declines: the defender is asked; he declines too: nothing happens.
        assert_eq!(answer(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (1, 0));
        assert_eq!(answer(&mut c, &mut e, false), (Flow::Next, vec![]));
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (1, 1));
        assert_eq!(c.pos.board.state(40).map(|s| s.base()), Some(crate::pstate::STANDING));
        // The attacker uses it: the defender is not asked, both go prone.
        let (mut c, mut e) = game(&[3, 40]);
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Next, vec![]));
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (2, 1));
        assert_eq!(c.pos.board.state(40).map(|s| s.base()), Some(PRONE));
        assert_eq!(c.pos.board.state(3).map(|s| (s.base(), s.is_active())), Some((PRONE, false)));
        // Only the defender has it: he is asked at once; with the ball the attacker's turn
        // end is taken back before the ball comes loose.
        let (mut c, mut e) = game(&[40]);
        c.pos.g.ball = crate::geom::Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (1, 0));
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[0], (ParamKey::RevertEndTurn, 1));
        assert!(out.contains(&(ParamKey::DroppedBallCarrier, 3)));
        assert!(c.pos.g.ball_moving);
        // Another command is not held.
        let (mut c, mut e) = game(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
    }

    /// wrestle_behaviour.rs `drop_both`: a Ball and Chain defender takes his own injury
    /// (`drop_player_rng`, no attacker), the attacker goes prone, then the defender's second
    /// Ball and Chain injury with the attacker as its attacker goes out (injury_type_ball_and_chain.rs
    /// `attacker_id_stored_in_context`): two INJURY_RESULTs, each a D16 and a D6.
    #[test]
    fn a_ball_and_chain_defender_takes_two_injuries() {
        use crate::injury::{kind, Injury};
        use crate::pstate::PRONE;
        let (mut c, mut e) = game(&[3]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[40].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 4);
        let first = fx.published(0).expect("the defender's own injury");
        let second = fx.published(1).expect("the injury with the attacker");
        assert!(fx.published(2).is_none());
        assert_eq!((first.key, second.key), (ParamKey::InjuryResult, ParamKey::InjuryResult));
        let (a, b) = (Injury::unpack(first.v).expect("a result"), Injury::unpack(second.v).expect("a result"));
        assert_eq!((a.kind, a.attacker, a.defender, a.armor_broken), (kind::BALL_AND_CHAIN, NO_SLOT, 40, true));
        assert_eq!((b.kind, b.attacker, b.defender, b.mode), (kind::BALL_AND_CHAIN_HIT, 3, 40, ApothecaryMode::Defender));
        assert!(b.is_casualty());
        assert_eq!(c.pos.board.state(3).map(|s| s.base()), Some(PRONE));
        assert_ne!(c.pos.board.state(40).map(|s| s.base()), Some(PRONE));
    }

    /// The defender is not asked without tackle zones before the block, nor against a
    /// blitzing Juggernaut.
    #[test]
    fn the_defender_is_not_always_asked() {
        let (mut c, mut e) = game(&[40]);
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((e.p[USING_ATTACKER], e.p[USING_DEFENDER]), (1, 1));
        let (mut c, mut e) = game(&[40]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Juggernaut);
        c.pos.players[3].set_skills(skills);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn the_old_state_is_stored() {
        let mut e = Entry::new(StepId::Wrestle);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[..3], [state_word(0x101).unwrap(), 0, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x80101 }), Recv::Unknown);
    }
}
