//! `StepJuggernaut`: `ffb-engine/src/step/action/block/step_juggernaut.rs` with the hook of
//! `skill_behaviour/bb2025/juggernaut_behaviour.rs` (the body is `execute_hook` of
//! `skill_behaviour/mixed/juggernaut_behaviour.rs`).
//!
//! Ported:
//!
//! - the step of an attacker who cannot use Juggernaut (no acting player, no blitz, no unused
//!   Juggernaut): the next step, nothing changes;
//! - a blitzing attacker with an unused Juggernaut: the skill-use question (the step waits);
//! - the answer (`handle_command`, `AbstractStep.handleSkillCommand`): the engine hands a
//!   `UseSkill` command to the step modifiers of the skill **the command names**, and only
//!   Juggernaut's own modifier applies to this step. So an answer naming Juggernaut stores
//!   used / not used; an answer naming any other skill (the agents' placeholder `Block`)
//!   stores nothing. Either way, and after any other command, the step runs again: without
//!   an answer it asks again;
//! - not used: the next step (Both Down stands);
//! - used: the defender gets his old state back, BLOCK_RESULT Push Back is published, then
//!   the pushback (`block_choice::init_pushback`), and the step goes to its success label.
//!
//! The pushback strips the ball as `init_pushback` says (Strip Ball).
//!
//! Not carried: the skill-use reports, the dialog, the pushback squares of the field model
//! (see `steps/pushback.rs`).
//!
//! Payload: the label, the old defender state (`PlayerState` id; none reads as id 0, which is
//! the engine's `unwrap_or_default`) and the answer (value + 1, 0 = not asked). Nothing is
//! consumed.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::block_choice::init_pushback;
use crate::steps::block_roll::result;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const OLD_DEFENDER_STATE: usize = 1;
/// `using_juggernaut`: value + 1, 0 = none.
pub const USING: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::flag("usingJuggernaut", USING).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`, the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[slot as usize];
    let has_juggernaut = p.has_skill(SkillId::Juggernaut) && !pos.used[slot as usize].has(SkillId::Juggernaut);
    if pos.acting.action != Some(PlayerAction::Blitz) || !has_juggernaut {
        return Flow::Next;
    }
    match e.p[USING] {
        // Not answered: the dialog.
        0 => {
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
            }
            Flow::Continue
        }
        // Not used: `ReportSkillUse(acting, Juggernaut, false, null)`.
        1 => {
            if D::RECORDS {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::Juggernaut, used: false, use_: su::NONE, null_skill: false });
            }
            Flow::Next
        }
        _ => {
            // `ReportSkillUse(acting, Juggernaut, true, PUSH_BACK_OPPONENT)`, first.
            if D::RECORDS {
                use crate::report::{su, Rep};
                ctx.dice.report(Rep::SkillUse { slot, skill: SkillId::Juggernaut, used: true, use_: su::PUSH_BACK_OPPONENT, null_skill: false });
            }
            let pos = &mut ctx.pos;
            // (Class a, m37) Both sequences with this step (Block, BlitzBlock) give it the
            // success label PUSHBACK, and InitBlocking published the old defender state on
            // every path here (its other ends jump to the end label).
            debug_assert!(e.p[OLD_DEFENDER_STATE] != 0 && e.p[GOTO_ON_SUCCESS] != 0, "Juggernaut without an old state or a label");
            let defender = pos.g.defender;
            if defender != NO_SLOT {
                // (No old state reads as id 0, the engine's `unwrap_or_default`.)
                pos.board.set_state(defender, crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]));
            }
            fx.publish(ParamKey::BlockResult, result::PUSHBACK);
            init_pushback(pos, &mut ctx.dice, fx);
            if e.p[GOTO_ON_SUCCESS] == 0 {
                return Flow::Next;
            }
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8))
        }
    }
}

/// `handle_command`: a `UseSkill` naming Juggernaut is the answer; then `execute_step`, also
/// after any other command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::USE_SKILL && a.b == SkillId::Juggernaut as i16 {
        e.p[USING] = (a.a != 0) as i16 + 1;
    }
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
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
    use crate::state::{Position, SkillSet};

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::Juggernaut), &mut fx);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        flow
    }

    /// `no_juggernaut_skill_goes_next`, `block_action_not_blitz_goes_next`,
    /// `already_used_juggernaut_goes_next`, `juggernaut_blitz_prompts`.
    #[test]
    fn only_a_usable_juggernaut_is_asked_for() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(run(&mut c), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Juggernaut);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Continue);
        c.pos.acting.action = Some(PlayerAction::Block);
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.used[3].insert(SkillId::Juggernaut);
        assert_eq!(run(&mut c), Flow::Next);
    }

    fn blitz() -> (Ctx<SeededDice>, Entry) {
        use crate::geom::Coord;
        use crate::pstate::{PState, BIT_ACTIVE, FALLING, MOVING};
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.g.defender = 40;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Juggernaut);
        c.pos.players[3].set_skills(skills);
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        c.pos.board.set_coord(40, Coord::new(6, 5));
        c.pos.board.set_state(40, PState(FALLING | BIT_ACTIVE));
        let mut e = Entry::new(StepId::Juggernaut);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::PUSHBACK as i32 });
        set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 });
        (c, e)
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, skill: SkillId, used: bool) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, used as i16, skill as i16), &mut fx);
        (flow, fx)
    }

    /// `AbstractStep.handleSkillCommand`: only the modifiers of the skill the command names
    /// see it. An answer that names another skill (the random agent's placeholder) is no
    /// answer: the step asks again, and nothing changes, however often it is sent.
    #[test]
    fn an_answer_naming_another_skill_leaves_the_question_open() {
        let (mut c, mut e) = blitz();
        let before = (c.pos.board.state(40), e);
        for _ in 0..3 {
            let (flow, fx) = answer(&mut c, &mut e, SkillId::Block, true);
            assert_eq!(flow, Flow::Continue);
            assert!(fx.published(0).is_none());
            assert_eq!((c.pos.board.state(40), e), before);
        }
        assert_eq!(c.dice.calls, 0);
    }

    /// `juggernaut_declined_goes_next`, `juggernaut_used_publishes_pushback_and_goes_to_label`.
    #[test]
    fn the_answer_keeps_both_down_or_turns_it_into_a_push() {
        use crate::geom::{Coord, Dir};
        use crate::steps::pushback::square_word;
        let (mut c, mut e) = blitz();
        let fallen = c.pos.board.state(40);
        let (flow, fx) = answer(&mut c, &mut e, SkillId::Juggernaut, false);
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        assert_eq!((c.pos.board.state(40), e.p[USING]), (fallen, 1));
        let (mut c, mut e) = blitz();
        let (flow, fx) = answer(&mut c, &mut e, SkillId::Juggernaut, true);
        assert_eq!(flow, Flow::Goto(Label::PUSHBACK));
        assert_eq!(c.pos.board.state(40), Some(crate::pstate::PState(0x101)));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::BlockResult, v: result::PUSHBACK }));
        let square = square_word(Coord::new(6, 5), Dir::East, true, false, false);
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::StartingPushbackSquare, v: square as i32 }));
        assert_eq!(fx.published(2), None);
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Juggernaut);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::PUSHBACK as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[..3], [Label::PUSHBACK as i16, state_word(0x101).unwrap(), 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x80101 }), Recv::Unknown);
    }
}
