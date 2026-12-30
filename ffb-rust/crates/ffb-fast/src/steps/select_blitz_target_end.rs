//! `StepSelectBlitzTargetEnd` (mixed/blitz, the BB2025 dispatch):
//! `ffb-engine/src/step/mixed/blitz/step_select_blitz_target_end.rs`, the last step of the
//! SelectBlitzTarget sequence.
//!
//! Ported: the end of the turn (the EndPlayerAction sequence); a cancelled selection (the
//! acting player is released, the selection goes, the Select sequence is pushed); a selected
//! target (the action is BLITZ_MOVE again, the folded blitz target is set, the blitz is used,
//! the Select sequence is pushed); a skipped selection (the same, and the player has moved); a
//! failed selection (END_MOVING ending the action); no selection (the next step). (m37 r11) A
//! cancelled selection that used a skill (marked used, the tracked grant taken off) and a
//! selected target of a player suffering Blood Lust with a Blood Lust action.
//!
//! Unported: a cancelled selection of a Squig Rage player (refused at entry); a grant of the
//! selection's skill that `Players::ungrant` cannot take off.
//!
//! Payload: end turn, the Blood Lust action (discriminant + 1, 0 = none).

use crate::acting::acted;
use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ap, ts};
use crate::steps::end_feeding::change_player_action_to_none;
use crate::steps::{Field, FieldKind};

pub const END_TURN: usize = 0;
/// `bloodlust_action`: discriminant + 1, 0 = none.
pub const BLOODLUST_ACTION: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::flag("endTurn", END_TURN),
    Field::new("playerAction", BLOODLUST_ACTION, FieldKind::PlayerAction, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

fn push_select(fx: &mut Fx) {
    seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false });
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[END_TURN] != 0 {
        pos.g.defender = NO_SLOT;
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: true, check_forgo: false },
        );
        return Flow::Next;
    }
    let Some(t) = pos.target else { return Flow::Next };
    let slot = pos.acting.slot;
    match t.status {
        ts::CANCELED => {
            // `has_acted_apart_from_roll` of a Squig Rage player is not ported.
            if slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
                debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
            let before = *pos;
            // (m37 r11) :74-90: the selection's used skills are marked used when the player has
            // acted, else the stalling mark is reset; their enhancements are taken off. The one
            // enhancement a selection can leave is the tracked grant of Frenzied Rush, Slashing
            // Nails or Shot to Nothing (`select_blitz_target` refuses the others), taken off with
            // `ungrant`.
            let has_acted = acted(pos);
            if !has_acted {
                pos.g.stalling = false;
            }
            let used = t.used_skills;
            for s in 0..SkillId::COUNT {
                let skill = SkillId::from_u8(s as u8);
                if !used.has(skill) {
                    continue;
                }
                if has_acted && slot != NO_SLOT {
                    crate::reroll::mark_skill_used(pos, slot, skill);
                }
                if matches!(skill, SkillId::FrenziedRush | SkillId::SlashingNails | SkillId::ShotToNothing)
                    && pos.players.grant() == Some(crate::players::Grant { slot, skill })
                    && !pos.players.ungrant()
                {
                    // (a) `select_blitz_target` took the selection only with a tracked grant,
                    // which `ungrant` takes off.
                    debug_assert!(false, "SelectBlitzTargetEnd: the selection's grant is not tracked");
                    *pos = before;
                    return Flow::Unported;
                }
            }
            if change_player_action_to_none(pos).is_err() {
                debug_assert!(false, "a Squig Rage retire, refused at entry (entry::class_c)");
                *pos = before;
                return Flow::Unported;
            }
            pos.target = None;
            push_select(fx);
            Flow::Next
        }
        ts::SELECTED => {
            if slot != NO_SLOT {
                crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::BlitzMove, false);
            }
            if t.selected != NO_SLOT {
                pos.folded_blitz_target = t.selected;
            }
            // (m37 r11) :145-166: a blitzer suffering Blood Lust with a Blood Lust action drops
            // the blitz target (its mark goes), has no defender, takes the Blood Lust action,
            // uses the blitz and goes on with the Move sequence carrying that action.
            if pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && e.p[BLOODLUST_ACTION] != 0 {
                let action = PlayerAction::from_u8((e.p[BLOODLUST_ACTION] - 1) as u8);
                if t.selected != NO_SLOT {
                    if let Some(state) = pos.board.state(t.selected) {
                        pos.board.set_state(t.selected, state.change_selected_blitz_target(false));
                    }
                }
                pos.g.defender = NO_SLOT;
                if slot != NO_SLOT {
                    crate::select::change_player_action_held(pos, &mut ctx.dice, slot, action, false);
                }
                pos.set_blitz_used(true);
                seqs::move_(
                    fx,
                    &seqs::MoveParams {
                        move_stack_len: 0,
                        gaze_victim: NO_SLOT,
                        move_start: crate::geom::Coord::NONE,
                        bloodlust_action: Some(action),
                    },
                );
                return Flow::Next;
            }
            pos.set_blitz_used(true);
            push_select(fx);
            Flow::Next
        }
        ts::SKIPPED => {
            if slot != NO_SLOT {
                crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::BlitzMove, false);
            }
            pos.set_blitz_used(true);
            pos.acting.set_flag(ap::HAS_MOVED, true);
            push_select(fx);
            Flow::Next
        }
        ts::FAILED => {
            seqs::end_moving_ending_the_action(fx);
            Flow::Next
        }
        _ => Flow::Next,
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => e.p[END_TURN] = (p.v != 0) as i16,
        ParamKey::BloodLustAction => {
            if p.v < -1 || p.v >= i16::MAX as i32 {
                debug_assert!(false, "a BLOOD_LUST_ACTION off the action codes");
                return Recv::Unknown;
            }
            e.p[BLOODLUST_ACTION] = p.v as i16 + 1;
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};
    use crate::state::{td, Position, TargetSel};

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    fn game(status: u8) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        pos.players[ATT as usize].stats[crate::state::stat::MA] = 6;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(8, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        let selected = if status == ts::SELECTED { DEF } else { NO_SLOT };
        pos.target = Some(TargetSel { status, selected, ..TargetSel::NEW });
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, fx.pushed().to_vec())
    }

    fn select_seq() -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        push_select(&mut fx);
        fx.pushed().to_vec()
    }

    fn step() -> Entry {
        Entry::new(StepId::SelectBlitzTargetEnd)
    }

    /// `selected_pushes_select_and_uses_the_blitz`: the action stays BLITZ_MOVE, the blitz is
    /// used by the acting player, the folded target is the selected player.
    #[test]
    fn a_selected_target_goes_back_to_the_select_sequence() {
        let mut c = game(ts::SELECTED);
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, select_seq());
        assert_eq!(pushed[0].step, StepId::InitSelecting);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::BlitzMove));
        assert_eq!(c.pos.folded_blitz_target, DEF);
        let t = *c.pos.active_turn();
        assert!(t.flag(td::BLITZ_USED));
        assert_eq!(t.blitzing, ATT);
        assert!(c.pos.target.is_some_and(|t| t.is_selected()));
        assert!(!c.pos.acting.flag(ap::HAS_MOVED));
    }

    /// `skipped_uses_the_blitz_and_marks_the_move`.
    #[test]
    fn a_skipped_selection_uses_the_blitz_and_the_player_has_moved() {
        let mut c = game(ts::SKIPPED);
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, select_seq());
        assert!(c.pos.active_turn().flag(td::BLITZ_USED));
        assert!(c.pos.acting.flag(ap::HAS_MOVED));
        assert_eq!(c.pos.folded_blitz_target, NO_SLOT);
    }

    /// `canceled_releases_the_player`: the acting player stands again and is nobody's, the
    /// selection is gone, the stalling mark is reset, the blitz is not used.
    #[test]
    fn a_cancelled_selection_releases_the_player() {
        let mut c = game(ts::CANCELED);
        c.pos.g.stalling = true;
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, select_seq());
        assert_eq!(c.pos.acting.slot, NO_SLOT);
        assert_eq!(c.pos.board.state(ATT), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.target.is_none());
        assert!(!c.pos.g.stalling);
        assert!(!c.pos.active_turn().flag(td::BLITZ_USED));
        // A blitzer who was prone goes back down.
        let mut c = game(ts::CANCELED);
        c.pos.acting.old_state = Some(PState(PRONE | BIT_ACTIVE));
        run(&mut c, &mut step());
        assert_eq!(c.pos.board.state(ATT), Some(PState(PRONE | BIT_ACTIVE)));
    }

    /// `failed_pushes_end_moving_with_end_player_action`.
    #[test]
    fn a_failed_selection_ends_the_action_through_end_moving() {
        let mut c = game(ts::FAILED);
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].step, StepId::EndMoving);
        assert_eq!(pushed[0].p[crate::steps::end_moving::END_PLAYER_ACTION], 1);
    }

    /// `end_turn_pushes_end_player_action`, `no_target_selection_state_returns_next`.
    #[test]
    fn the_end_of_the_turn_and_no_selection() {
        let mut c = game(ts::SELECTED);
        c.pos.g.defender = DEF;
        let mut e = step();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::end_player_action(
            &mut want,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: true, check_forgo: false },
        );
        assert_eq!(pushed, want.pushed().to_vec());
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert!(!c.pos.active_turn().flag(td::BLITZ_USED));

        let mut c = game(ts::STARTED);
        c.pos.target = None;
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert!(pushed.is_empty());
        let mut c = game(ts::STARTED);
        assert_eq!(run(&mut c, &mut step()), (Flow::Next, Vec::new()));
    }

    /// (m37 r11) step_select_blitz_target_end.rs :145-166: a selected target of a blitzer
    /// suffering Blood Lust with a Blood Lust action: the target's mark goes, no defender, the
    /// action is the Blood Lust action, the blitz is used and the Move sequence (with the action)
    /// follows.
    #[test]
    fn a_blood_lust_blitzer_drops_the_target_and_moves() {
        let mut c = game(ts::SELECTED);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        c.pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE).change_selected_blitz_target(true));
        c.pos.g.defender = DEF;
        let mut e = step();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 }), Recv::Pass);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::move_(
            &mut want,
            &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: Some(PlayerAction::Move) },
        );
        assert_eq!(pushed, want.pushed().to_vec());
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(c.pos.active_turn().flag(td::BLITZ_USED));
        assert_eq!(c.pos.folded_blitz_target, DEF);
    }

    /// (m37 r11) :66-101: a cancelled selection that used a skill: acted, the skill is marked
    /// used and the stalling mark stays; not acted, it is reset; either way the player is
    /// released and the Select sequence follows.
    #[test]
    fn a_cancelled_selection_with_a_used_skill() {
        for has_moved in [false, true] {
            let mut c = game(ts::CANCELED);
            c.pos.g.stalling = true;
            c.pos.acting.set_flag(ap::HAS_MOVED, has_moved);
            let mut t = c.pos.target.unwrap();
            t.used_skills.insert(SkillId::Juggernaut);
            c.pos.target = Some(t);
            let (flow, pushed) = run(&mut c, &mut step());
            assert_eq!((flow, pushed), (Flow::Next, select_seq()));
            assert_eq!(c.pos.g.stalling, has_moved);
            // (The mark goes to the activation's set, which the release then clears.)
            assert_eq!(c.pos.acting.slot, NO_SLOT);
            assert!(c.pos.target.is_none());
        }
    }
}
