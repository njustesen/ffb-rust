//! bb2025 `StepBloodLust`: `ffb-engine/src/step/bb2025/shared/step_blood_lust.rs` with the hook
//! `skill_behaviour/bb2025/blood_lust_behaviour.rs`.
//!
//! Ported: every path without a roll (turn mode without negative traits, nobody acting, no
//! Blood Lust, already rolled this activation): the next step runs and nothing changes.
//!
//! Unported: the roll itself. Its target is `max(2, value of the skill - 1 on a blitz or block
//! action)`, and the value a player's Blood Lust carries (2+, 3+, ..) is not held by
//! `Position`. The step reports itself unported before the die is drawn. The answer to the
//! action-change dialog and a pending re-roll (`status`, the re-roll fields) are not held
//! (`UNSET`); the engine looks at a WAIT_FOR_ACTION_CHANGE status before anything else.
//!
//! Payload: the failure label (none = the engine's `None`, which goes to the next step) and
//! the BLOOD_LUST_ACTION as discriminant + 1 (0 = none). Neither is read on a ported path.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NONE};

pub const GOTO_ON_FAILURE: usize = 0;
/// `bloodlust_action`: the `PlayerAction` discriminant + 1; 0 = none.
pub const ACTION: usize = 1;

/// `playerAction` is held as discriminant + 1, so the loader must add 1 (0 when absent).
pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("playerAction", ACTION, FieldKind::PlayerAction, 0).plus_one(),
];
/// `AbstractStepWithReRoll`'s keys and the action status: set only while the step waits (the
/// step leaves the stack in the execution that sets SUCCESS or FAILURE).
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "status"];

/// `TurnMode::check_negatraits`.
fn check_negatraits(m: TurnMode) -> bool {
    !matches!(
        m,
        TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::DumpOffPassBlock
            | TurnMode::BombHome
            | TurnMode::BombHomeBlitz
            | TurnMode::BombAway
            | TurnMode::BombAwayBlitz
    )
}

/// `start` (`execute_step`): the hook of `BloodLustBehaviour`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    // `hasUnusedSkill(actingPlayer, skill)`: the activation's set.
    let do_roll =
        pos.players[slot as usize].has_skill(SkillId::BloodLust) && !pos.acting.used_skills.has(SkillId::BloodLust);
    if do_roll {
        // The skill's value decides the target.
        return Flow::Unported;
    }
    // No failure: status SUCCESS, next step.
    Flow::Next
}

/// `set_parameter`: GOTO_LABEL_ON_FAILURE and BLOOD_LUST_ACTION are stored; nothing is
/// consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::BloodLustAction => e.p[ACTION] = if p.v == NONE as i32 { 0 } else { p.v as i16 + 1 },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const P: u8 = 3;

    /// A standing, active vampire `P` at (5,5), acting with a MOVE in a regular home turn.
    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BloodLust);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut e = Entry::new(StepId::BloodLust);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        let before = e;
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, before);
        flow
    }

    fn unchanged(c: &Ctx<SeededDice>) {
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting.used_skills.is_empty());
        assert_eq!(c.pos.acting.flags, 0);
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx();
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c), Flow::Next);
        unchanged(&c);
        let mut c = ctx();
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
        unchanged(&c);
    }

    #[test]
    fn turn_modes_without_negative_traits_skip_the_roll() {
        for mode in [
            TurnMode::KickoffReturn,
            TurnMode::PassBlock,
            TurnMode::DumpOffPassBlock,
            TurnMode::BombHome,
            TurnMode::BombHomeBlitz,
            TurnMode::BombAway,
            TurnMode::BombAwayBlitz,
        ] {
            let mut c = ctx();
            c.pos.g.turn_mode = mode;
            assert_eq!(run(&mut c), Flow::Next, "{mode:?}");
            unchanged(&c);
        }
    }

    /// Rolled once per activation.
    #[test]
    fn a_skill_used_this_activation_is_not_rolled_again() {
        let mut c = ctx();
        c.pos.acting.used_skills.insert(SkillId::BloodLust);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        assert_eq!(c.pos.acting.flags, 0);
    }

    /// The roll needs the skill's value: unported before the die.
    #[test]
    fn the_roll_is_unported_before_the_die() {
        let mut c = ctx();
        assert_eq!(run(&mut c), Flow::Unported);
        unchanged(&c);
        // The player's own used set does not stop the roll.
        let mut c = ctx();
        c.pos.players[P as usize].used.insert(SkillId::BloodLust);
        assert_eq!(run(&mut c), Flow::Unported);
    }

    /// `set_parameter`: the label and the action; a new entry holds none of either.
    #[test]
    fn the_label_and_the_action_are_stored() {
        let mut e = Entry::new(StepId::BloodLust);
        assert_eq!((e.p[GOTO_ON_FAILURE], e.p[ACTION]), (Label::None as i16, 0));
        let label = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_MOVING as i32 };
        assert_eq!(set_param(&mut e, &label), Recv::Pass);
        let action = Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 };
        assert_eq!(set_param(&mut e, &action), Recv::Pass);
        assert_eq!((e.p[GOTO_ON_FAILURE], e.p[ACTION]), (Label::END_MOVING as i16, PlayerAction::Move as i16 + 1));
        let none = Param { key: ParamKey::BloodLustAction, v: NONE as i32 };
        assert_eq!(set_param(&mut e, &none), Recv::Pass);
        assert_eq!(e.p[ACTION], 0);
        let before = e;
        for key in [ParamKey::EndPlayerAction, ParamKey::MoveStack, ParamKey::BlockDefenderId] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
