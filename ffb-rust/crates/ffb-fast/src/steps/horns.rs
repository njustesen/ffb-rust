//! `StepHorns` with the `HornsBehaviour` hook: `ffb-engine/src/step/action/block/step_horns.rs`,
//! `ffb-engine/src/skill_behaviour/common/horns_behaviour.rs`.
//!
//! Ported whole: an acting player with Horns on a BLITZ marks the skill used (the strength
//! itself is counted at the block roll). The report is not state.
//!
//! Payload: `using_horns` as the hook left it, value + 1 (0 = the step has not run).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::SKILLS_USAGE_REGULAR;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

/// `state_using_horns`: 0 = none, 1 = false, 2 = true.
pub const USING_HORNS: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("usingHorns", USING_HORNS).plus_one()];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step` → the Horns hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        e.p[USING_HORNS] = 1;
        return Flow::Next;
    }
    let using = pos.players[slot as usize].has_skill(SkillId::Horns) && pos.acting.action == Some(PlayerAction::Blitz);
    e.p[USING_HORNS] = using as i16 + 1;
    if using {
        // `mark_skill_used`: the activation's set, and the player's own set when the skill's
        // usage is tracked outside the activation.
        let skill = SkillId::Horns;
        pos.acting.used_skills.insert(skill);
        let regular = SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 1;
        if !regular {
            pos.used[slot as usize].insert(skill);
        }
        // `ReportSkillUse(acting, Horns, true, INCREASE_STRENGTH_BY_1)`.
        if D::RECORDS {
            use crate::report::{su, Rep};
            ctx.dice.report(Rep::SkillUse { slot, skill, used: true, use_: su::INCREASE_STRENGTH_BY_1, null_skill: false });
        }
    }
    Flow::Next
}

/// `set_parameter`: the step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::{Position, SkillSet};

    fn game(horns: bool, action: PlayerAction) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = 1;
        pos.acting.action = Some(action);
        if horns {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Horns);
            pos.players[1].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> (Flow, Entry) {
        let mut e = Entry::new(StepId::Horns);
        let flow = start(c, &mut e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        (flow, e)
    }

    /// `horns_with_blitz_marks_skill_used`, `horns_with_blitz_sets_using_horns_true`.
    #[test]
    fn horns_on_a_blitz_are_marked_used() {
        let mut c = game(true, PlayerAction::Blitz);
        let (flow, e) = run(&mut c);
        assert_eq!((flow, e.p[USING_HORNS]), (Flow::Next, 2));
        assert!(c.pos.acting.used_skills.has(SkillId::Horns));
        assert!(!c.pos.used[1].has(SkillId::Horns));
    }

    /// `no_acting_player_returns_next`, `no_horns_skill_returns_next_no_event`,
    /// `horns_with_block_action_skips`.
    #[test]
    fn without_horns_or_a_blitz_nothing_changes() {
        for mut c in [game(false, PlayerAction::Blitz), game(true, PlayerAction::Block), game(true, PlayerAction::BlitzMove)] {
            let acting = c.pos.acting;
            let (flow, e) = run(&mut c);
            assert_eq!((flow, e.p[USING_HORNS]), (Flow::Next, 1));
            assert_eq!(c.pos.acting, acting);
        }
        let mut c = game(true, PlayerAction::Blitz);
        c.pos.acting.slot = NO_SLOT;
        let acting = c.pos.acting;
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.acting, acting);
    }
}
