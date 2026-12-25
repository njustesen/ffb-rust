//! `StepRemoveTargetSelectionState` (mixed/blitz, the BB2025 dispatch):
//! `ffb-engine/src/step/mixed/blitz/step_remove_target_selection_state.rs`.
//!
//! Ported whole: the selected player loses its target marks; unless the model data is retained
//! the acting player's tracked skill enhancement goes
//! (`mark_skills_tracked_outside_of_activation_and_remove_effects`, `end_feeding::
//! remove_tracked_effects`; unported in a table a raise led to), a committed selection marks
//! the acting player as having triggered an effect and the state goes.
//!
//! Payload: retain the model data.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::Field;

pub const RETAIN: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("retainModelData", RETAIN)];
pub const UNSET: &[&str] = &[];

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if let Some(t) = pos.target {
        if t.selected != NO_SLOT {
            if let Some(state) = pos.board.state(t.selected) {
                pos.board.set_state(t.selected, state.remove_all_target_selections());
            }
        }
        if e.p[RETAIN] == 0 {
            if super::end_feeding::remove_tracked_effects(pos).is_err() {
                return Flow::Unported;
            }
            if t.committed {
                pos.acting.set_flag(ap::HAS_TRIGGERED_EFFECT, true);
            }
            pos.target = None;
        }
    }
    Flow::Next
}

/// `handle_command` = `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter`: RETAIN is stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::Retain {
        e.p[RETAIN] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::{ts, Position, TargetSel};

    /// `no_target_selection_state_returns_next`.
    #[test]
    fn no_target_selection_state_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut fx = Box::new(Fx::new());
        for retain in [0, 1] {
            let mut e = Entry::new(StepId::RemoveTargetSelectionState).with(RETAIN, retain);
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e.p[RETAIN], retain);
        }
        assert!(fx.pushed().is_empty());
    }

    fn selected(committed: bool) -> Ctx<SeededDice> {
        use crate::geom::Coord;
        use crate::pstate::{PState, BIT_SELECTED_BLITZ_TARGET, STANDING};
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.board.set_coord(40, Coord::new(6, 5));
        c.pos.board.set_state(40, PState(STANDING | BIT_SELECTED_BLITZ_TARGET));
        c.pos.acting.slot = 1;
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: 40, committed, ..TargetSel::NEW });
        c
    }

    /// `clears_target_selection_state_when_retain_false` and `committed_state_is_cleared`: the
    /// target loses its mark, the state goes, a committed one leaves the triggered effect.
    #[test]
    fn without_retain_the_state_goes() {
        for committed in [false, true] {
            let mut c = selected(committed);
            let mut fx = Box::new(Fx::new());
            let mut e = Entry::new(StepId::RemoveTargetSelectionState);
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(c.pos.target.is_none());
            assert!(!c.pos.board.state(40).unwrap().is_selected_blitz_target());
            assert_eq!(c.pos.acting.flag(ap::HAS_TRIGGERED_EFFECT), committed);
        }
    }

    /// Java `markSkillsTrackedOutsideOfActivationAndRemoveEffects` before the committed mark
    /// (engine: step_select_blitz_target.rs::blitz_end_without_acting_keeps_frenzied_rush): the
    /// acting player's enhancement goes; the triggered effect set after it does not make the
    /// skill used; with the model data retained it stays.
    #[test]
    fn without_retain_the_tracked_enhancement_goes() {
        use crate::enums::SkillId;
        use crate::players::Grant;
        use crate::state::PlayerData;
        let mut frenzy = crate::state::SkillSet::EMPTY;
        frenzy.insert(SkillId::Frenzy);
        for retain in [0, 1] {
            let mut c = selected(true);
            c.pos.players[1] = PlayerData::new([6, 3, 3, 4, 9], frenzy, crate::props::PropSet::EMPTY);
            c.pos.players.set_grant(Grant { slot: 1, skill: SkillId::FrenziedRush }, PlayerData::EMPTY);
            let mut e = Entry::new(StepId::RemoveTargetSelectionState).with(RETAIN, retain);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.players.grant().is_none(), retain == 0);
            assert_eq!(c.pos.players[1] == PlayerData::EMPTY, retain == 0);
            assert!(!c.pos.used[1].has(SkillId::FrenziedRush));
        }
    }

    /// `retains_target_selection_state_when_retain_true`: only the mark on the target goes.
    #[test]
    fn with_retain_the_state_stays() {
        let mut c = selected(true);
        let before = c.pos.target;
        let mut fx = Box::new(Fx::new());
        let mut e = Entry::new(StepId::RemoveTargetSelectionState).with(RETAIN, 1);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.target, before);
        assert!(!c.pos.board.state(40).unwrap().is_selected_blitz_target());
        assert!(!c.pos.acting.flag(ap::HAS_TRIGGERED_EFFECT));
    }

    /// `set_parameter_retain_stores_value`.
    #[test]
    fn retain_is_stored_and_nothing_else() {
        let mut e = Entry::new(StepId::RemoveTargetSelectionState);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::Retain, v: 1 }), Recv::Pass);
        assert_eq!(e.p[RETAIN], 1);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
