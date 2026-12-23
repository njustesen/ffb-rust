//! `StepWrestle`: `ffb-engine/src/step/action/block/step_wrestle.rs` with the hook of
//! `skill_behaviour/bb2025/wrestle_behaviour.rs`.
//!
//! Ported: the step when neither player has Wrestle (and of no acting player): nobody is
//! asked, nothing is performed, the next step.
//!
//! Unported: an attacker or a defender with Wrestle (the two dialogs, the cancelling
//! Juggernaut, both players placed prone).
//!
//! Payload: the old defender state (`PlayerState` id) and the two answers (value + 1, 0 = not
//! asked). Nothing is consumed.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// `using_wrestle_attacker`: value + 1, 0 = none.
pub const USING_ATTACKER: usize = 1;
/// `using_wrestle_defender`: value + 1, 0 = none.
pub const USING_DEFENDER: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::new("playerStateOld", OLD_DEFENDER_STATE, FieldKind::Int, 0),
    Field::flag("usingWrestleAttacker", USING_ATTACKER).plus_one(),
    Field::flag("usingWrestleDefender", USING_DEFENDER).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`, the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return Flow::Next;
    }
    let defender = pos.g.defender;
    let has = |slot| slot != NO_SLOT && pos.players[slot as usize].has_skill(SkillId::Wrestle);
    if has(attacker) || has(defender) || e.p[USING_ATTACKER] != 0 || e.p[USING_DEFENDER] != 0 {
        return Flow::Unported;
    }
    // Both answers are "no" (the entry leaves the stack with them).
    Flow::Next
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

    /// `no_wrestle_skill_goes_next`, `no_acting_player_goes_next`; the prompts of
    /// `attacker_with_wrestle_prompts` and `defender_with_wrestle_prompts` are unported.
    #[test]
    fn only_a_player_with_wrestle_is_unported() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c), Flow::Next);
        c.pos.acting.slot = 3;
        c.pos.g.defender = 40;
        assert_eq!(run(&mut c), Flow::Next);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Wrestle);
        c.pos.players[40].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Unported);
        c.pos.players[40].set_skills(SkillSet::EMPTY);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Unported);
    }

    #[test]
    fn the_old_state_is_stored() {
        let mut e = Entry::new(StepId::Wrestle);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(e.p[..3], [0x101, 0, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x8101 }), Recv::Unknown);
    }
}
