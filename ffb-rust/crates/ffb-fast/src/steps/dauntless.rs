//! `StepDauntless` with the `DauntlessBehaviour` hook:
//! `ffb-engine/src/step/action/block/step_dauntless.rs`,
//! `ffb-engine/src/skill_behaviour/mixed/dauntless_behaviour.rs` (`execute`).
//!
//! Ported: the step of a player who does not roll: no acting player, no unused Dauntless, or a
//! block kind other than the regular one.
//!
//! Unported: an attacker with an unused Dauntless on a regular block. Whether he rolls depends
//! on his strength without modifiers (`Player.strength`), which `Position` does not hold; the
//! roll, its re-roll and the Indomitable offer follow from it.
//!
//! Payload: the five block kinds as bits of one word. The re-roll fields and `status` are only
//! set on the unported path.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const KINDS: usize = 0;

pub const K_STAB: i16 = 1 << 0;
pub const K_CHAINSAW: i16 = 1 << 1;
pub const K_VOMIT: i16 = 1 << 2;
pub const K_BREATHE_FIRE: i16 = 1 << 3;
pub const K_CHOMP: i16 = 1 << 4;

pub const FIELDS: &[Field] = &[
    Field::bit("usingStab", KINDS, 0),
    Field::bit("usingChainsaw", KINDS, 1),
    Field::bit("usingVomit", KINDS, 2),
    Field::bit("usingBreatheFire", KINDS, 3),
    Field::bit("usingChomp", KINDS, 4),
];
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "status"];

/// `start` (`execute_step` → the Dauntless hook; the other hooks act on a status only).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[slot as usize];
    let has_dauntless = p.has_skill(SkillId::Dauntless) && !pos.used[slot as usize].has(SkillId::Dauntless);
    // `uses_special_action`: any block kind.
    if has_dauntless && e.p[KINDS] == 0 {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let bit = match p.key {
        ParamKey::UsingStab => K_STAB,
        ParamKey::UsingChainsaw => K_CHAINSAW,
        ParamKey::UsingVomit => K_VOMIT,
        ParamKey::UsingBreatheFire => K_BREATHE_FIRE,
        ParamKey::UsingChomp => K_CHOMP,
        _ => return Recv::Pass,
    };
    if p.v != 0 {
        e.p[KINDS] |= bit;
    } else {
        e.p[KINDS] &= !bit;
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

    fn ctx(dauntless: bool) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = 3;
        if dauntless {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Dauntless);
            pos.players[3].set_skills(skills);
        }
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `no_dauntless_skill_goes_next`, `no_acting_player_returns_next`.
    #[test]
    fn a_player_without_dauntless_goes_on() {
        assert_eq!(run(&mut ctx(false), &mut Entry::new(StepId::Dauntless)), Flow::Next);
        let mut c = ctx(true);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Dauntless)), Flow::Next);
        // Used up.
        let mut c = ctx(true);
        c.pos.used[3].insert(SkillId::Dauntless);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Dauntless)), Flow::Next);
    }

    /// `dauntless_with_higher_strength_defender_rolls` and its siblings: the roll is unported;
    /// `using_stab_skips_dauntless`: a block kind skips it.
    #[test]
    fn an_unused_dauntless_is_unported_on_a_regular_block_only() {
        let mut c = ctx(true);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Dauntless)), Flow::Unported);
        for key in [ParamKey::UsingStab, ParamKey::UsingChainsaw, ParamKey::UsingVomit, ParamKey::UsingBreatheFire, ParamKey::UsingChomp] {
            let mut e = Entry::new(StepId::Dauntless);
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(run(&mut c, &mut e), Flow::Next);
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), Recv::Pass);
            assert_eq!(e, Entry::new(StepId::Dauntless));
        }
    }
}
