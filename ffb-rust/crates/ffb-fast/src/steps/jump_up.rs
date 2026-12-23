//! `StepJumpUp`: `ffb-engine/src/step/action/select/step_jump_up.rs` with its bb2025 hook,
//! `ffb-engine/src/skill_behaviour/mixed/jump_up_behaviour.rs` `execute_hook_1121` (the
//! OPTIONAL_DODGE_MODIFIERS flow, on at the newest revision).
//!
//! Ported: every path without a roll. No acting player; no roll kept, no re-roll used and the
//! player not (standing up, not moved, with an unused Jump Up); an action that is not a block
//! action. And the kept failure (`endPlayerAction` set): prone and inactive, END_PLAYER_ACTION,
//! the failure label.
//!
//! Unported: the Jump Up roll itself (a block action of such a player, or a kept roll: the
//! modifier search, the modifier-choice and re-roll offer), and the answer to an open offer
//! (`awaitingRescue`).
//!
//! Payload: the failure label, and four of the 1121 state fields: the kept roll, awaiting
//! rescue, re-roll used, end player action.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::PRONE;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_FAILURE: usize = 0;
pub const ROLL: usize = 1;
pub const AWAITING_RESCUE: usize = 2;
pub const RE_ROLL_USED: usize = 3;
pub const END_PLAYER_ACTION: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("jumpUpRoll", ROLL, FieldKind::Int, 0),
    Field::flag("awaitingRescue", AWAITING_RESCUE),
    Field::flag("reRollUsed", RE_ROLL_USED),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
];
/// `AbstractStepWithReRoll`'s keys and the chosen modifier skills.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

/// `PlayerAction::is_block_action`.
fn is_block_action(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Block
            | PlayerAction::ViciousVines
            | PlayerAction::BreatheFire
            | PlayerAction::Chainsaw
            | PlayerAction::Stab
            | PlayerAction::ProjectileVomit
            | PlayerAction::Chomp
    )
}

/// `start` (`execute_step`, then the hook).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if e.p[END_PLAYER_ACTION] != 0 {
        // `fail_jump_up`
        e.p[AWAITING_RESCUE] = 0;
        e.p[END_PLAYER_ACTION] = 1;
        if slot != NO_SLOT {
            if let Some(ps) = pos.board.state(slot) {
                pos.board.set_state(slot, ps.change_base(PRONE).change_active(false));
            }
        }
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
    }
    // An open offer is answered with the re-roll fields, which are not held.
    if e.p[AWAITING_RESCUE] != 0 {
        return Flow::Unported;
    }
    // `execute_hook_1121`
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let p = &pos.players[slot as usize];
    let jump_up = SkillId::JumpUp;
    let has_unused_jump_up = p.has_skill(jump_up) && !p.used.has(jump_up) && !pos.acting.used_skills.has(jump_up);
    let entered = e.p[ROLL] > 0
        || e.p[RE_ROLL_USED] != 0
        || (pos.acting.flag(ap::STANDING_UP) && !pos.acting.flag(ap::HAS_MOVED) && has_unused_jump_up);
    if !entered {
        return Flow::Next;
    }
    pos.g.concession_possible = false;
    let action = pos.acting.action;
    if !(action.is_some_and(is_block_action) || action == Some(PlayerAction::MultipleBlock)) {
        return Flow::Next;
    }
    // The Jump Up roll.
    Flow::Unported
}

/// `set_parameter`: the failure label. Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, STANDING};
    use crate::state::{stat, Position, SkillSet};

    const P1: u8 = 3;

    /// The engine tests' `make_game_block_standing_up`: a standing-up blocker that has not
    /// moved, with or without Jump Up.
    fn block_standing_up(jump_up: bool) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.board.set_coord(P1, Coord::new(5, 7));
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE));
        c.pos.players[P1 as usize].stats = [6, 3, 3, 4, 8];
        assert_eq!(c.pos.players[P1 as usize].stats[stat::AG], 3);
        if jump_up {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::JumpUp);
            c.pos.players[P1 as usize].set_skills(skills);
        }
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(PlayerAction::Block);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c.pos.g.concession_possible = true;
        c
    }

    fn step() -> Entry {
        Entry::new(StepId::JumpUp).with(GOTO_ON_FAILURE, Label::END_SELECTING as i16)
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// The pass-through leaves the position as it is.
    fn passes(c: &mut Ctx<SeededDice>) {
        let (acting, state) = (c.pos.acting, c.pos.board.state(P1));
        let mut e = step();
        assert_eq!(run(c, &mut e), Flow::Next);
        assert_eq!(e, step());
        assert_eq!(c.pos.acting, acting);
        assert_eq!(c.pos.board.state(P1), state);
        assert!(c.pos.g.concession_possible);
    }

    /// `no_acting_player_skips`.
    #[test]
    fn no_acting_player_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.acting.slot = NO_SLOT;
        passes(&mut c);
    }

    /// `not_standing_up_skips`, `already_moved_skips`, `no_jump_up_skill_skips`.
    #[test]
    fn a_player_with_nothing_to_roll_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        passes(&mut c);
        let mut c = block_standing_up(true);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        passes(&mut c);
        passes(&mut block_standing_up(false));
    }

    /// `skill_already_used_skips`: used on the player, or in this activation.
    #[test]
    fn a_used_jump_up_goes_on() {
        let mut c = block_standing_up(true);
        c.pos.players[P1 as usize].used.insert(SkillId::JumpUp);
        passes(&mut c);
        let mut c = block_standing_up(true);
        c.pos.acting.used_skills.insert(SkillId::JumpUp);
        passes(&mut c);
    }

    /// `non_block_action_skips` (bb2025: neither moved nor marked used); the hook has entered,
    /// so a concession is no longer possible.
    #[test]
    fn a_jump_up_player_who_does_not_block_goes_on() {
        for action in [Some(PlayerAction::Move), Some(PlayerAction::Blitz), Some(PlayerAction::Foul), None] {
            let mut c = block_standing_up(true);
            c.pos.acting.action = action;
            let acting = c.pos.acting;
            assert_eq!(run(&mut c, &mut step()), Flow::Next, "{action:?}");
            assert_eq!(c.pos.acting, acting);
            assert!(!c.pos.g.concession_possible);
        }
    }

    /// `multiple_block_triggers_roll` and the roll tests: the roll is not ported, for every
    /// block action, and for a roll kept or a re-roll used whatever the player.
    #[test]
    fn the_jump_up_roll_is_unported() {
        for action in [
            PlayerAction::Block,
            PlayerAction::MultipleBlock,
            PlayerAction::ViciousVines,
            PlayerAction::BreatheFire,
            PlayerAction::Chainsaw,
            PlayerAction::Stab,
            PlayerAction::ProjectileVomit,
            PlayerAction::Chomp,
        ] {
            let mut c = block_standing_up(true);
            c.pos.acting.action = Some(action);
            assert_eq!(run(&mut c, &mut step()), Flow::Unported, "{action:?}");
        }
        for at in [ROLL, RE_ROLL_USED] {
            let mut c = block_standing_up(false);
            assert_eq!(run(&mut c, &mut step().with(at, 1)), Flow::Unported);
        }
        // An open offer, before anything else is looked at.
        let mut c = block_standing_up(false);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut step().with(AWAITING_RESCUE, 1)), Flow::Unported);
    }

    /// `StepJumpUp::execute_step` with `end_player_action` kept → `fail_jump_up`
    /// (`failed_roll_goes_to_label_and_makes_prone`): prone and inactive with the other flags
    /// kept, END_PLAYER_ACTION, the failure label.
    #[test]
    fn a_kept_failure_fails_again() {
        let mut c = block_standing_up(false);
        c.pos.board.set_state(P1, PState(STANDING | BIT_ACTIVE | BIT_ROOTED));
        let mut e = step().with(END_PLAYER_ACTION, 1).with(AWAITING_RESCUE, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ROOTED)));
        assert_eq!((e.p[AWAITING_RESCUE], e.p[END_PLAYER_ACTION]), (0, 1));
        assert!(c.pos.g.concession_possible);
        // The publish reaches the step itself, which stores nothing for it.
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }

    /// `set_parameter_stores_goto_label`.
    #[test]
    fn the_failure_label_is_stored() {
        let mut e = Entry::new(StepId::JumpUp);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e, step());
    }
}
