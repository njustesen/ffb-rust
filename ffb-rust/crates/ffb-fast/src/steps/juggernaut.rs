//! `StepJuggernaut`: `ffb-engine/src/step/action/block/step_juggernaut.rs` with the hook of
//! `skill_behaviour/bb2025/juggernaut_behaviour.rs` (the body is `execute_hook` of
//! `skill_behaviour/mixed/juggernaut_behaviour.rs`).
//!
//! Ported: the step of an attacker who cannot use Juggernaut (no acting player, no blitz, no
//! unused Juggernaut): the next step, nothing changes.
//!
//! Unported: a blitzing attacker with an unused Juggernaut: the skill use dialog, and its
//! answer (the push instead of Both Down).
//!
//! Payload: the label, the old defender state (`PlayerState` id) and the answer (value + 1,
//! 0 = not asked). Nothing is consumed.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const OLD_DEFENDER_STATE: usize = 1;
/// `using_juggernaut`: value + 1, 0 = none.
pub const USING: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::flag("usingJuggernaut", USING).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`, the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[slot as usize];
    let has_juggernaut = p.has_skill(SkillId::Juggernaut) && !pos.used[slot as usize].has(SkillId::Juggernaut);
    if pos.acting.action != Some(PlayerAction::Blitz) || !has_juggernaut {
        return Flow::Next;
    }
    // The dialog, or its answer.
    Flow::Unported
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
    /// `already_used_juggernaut_goes_next`; `juggernaut_blitz_prompts` is unported.
    #[test]
    fn only_a_usable_juggernaut_is_unported() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(run(&mut c), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Juggernaut);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Unported);
        c.pos.acting.action = Some(PlayerAction::Block);
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.used[3].insert(SkillId::Juggernaut);
        assert_eq!(run(&mut c), Flow::Next);
    }

    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Juggernaut);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::PUSHBACK as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[..3], [Label::PUSHBACK as i16, 0x101, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x8101 }), Recv::Unknown);
    }
}
