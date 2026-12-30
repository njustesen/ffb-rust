//! bb2025 `StepEndFouling`: `ffb-engine/src/step/bb2025/foul/step_end_fouling.rs`, the last
//! step of the Foul sequence.
//!
//! Ported: the game's defender is cleared (FOUL_CLEARS_DEFENDER is on); a fouler that can move
//! after the foul (Quick Foul) and has a move left goes on with a Select sequence as a MOVE
//! action; else the EndPlayerAction sequence. A fouler suffering Blood Lust with a Blood Lust
//! action changes to it and goes on with the Move sequence, `hasFouled` cleared (12-25 tenth
//! run).
//!
//! Unported: the Blood Lust continuation without an acting player. (The action changes are
//! held since m37: `select::change_player_action_held`.)
//!
//! Payload: the flags and the Blood Lust action (discriminant + 1, 0 = none).

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::is_next_move_possible;
use crate::props::prop;
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::{Field, FieldKind, NONE};

pub const FLAGS: usize = 0;
/// `bloodlust_action`: discriminant + 1, 0 = none.
pub const BLOODLUST_ACTION: usize = 1;

pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const F_CHECK_FORGO: i16 = 1 << 2;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::bit("checkForgo", FLAGS, 2),
    Field::new("playerAction", BLOODLUST_ACTION, FieldKind::PlayerAction, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let on_pitch = slot != NO_SLOT && pos.board.coord(slot).is_some();
    pos.g.defender = NO_SLOT;
    // Blood Lust: the action the player changed to, the Move sequence, `hasFouled` cleared.
    if pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && e.p[BLOODLUST_ACTION] != 0 {
        let action = PlayerAction::from_u8((e.p[BLOODLUST_ACTION] - 1) as u8);
        if slot == NO_SLOT {
            // (a) SUFFERING_BLOOD_LUST is a flag of the acting player.
            debug_assert!(false, "Blood Lust without an acting player");
            return Flow::Unported;
        }
        crate::select::change_player_action_held(pos, &mut ctx.dice, slot, action, false);
        seqs::move_(
            fx,
            &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: crate::geom::Coord::NONE, bloodlust_action: None },
        );
        pos.acting.set_flag(ap::HAS_FOULED, false);
        return Flow::Next;
    }
    let end_turn = e.p[FLAGS] & F_END_TURN != 0;
    if !end_turn && on_pitch && pos.players[slot as usize].has_prop(prop::CAN_MOVE_AFTER_FOUL) && is_next_move_possible(pos, false) {
        seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
        crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::Move, false);
        pos.acting.set_flag(ap::STANDING_UP, false);
        pos.acting.set_flag(ap::MOVE_AFTER_FOUL, true);
        return Flow::Next;
    }
    seqs::end_player_action(
        fx,
        &seqs::EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn,
            check_forgo: e.p[FLAGS] & F_CHECK_FORGO != 0,
        },
    );
    Flow::Next
}

fn set_flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

/// `set_parameter` with `consumes_parameter`: the four keys are consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndPlayerAction => set_flag(e, F_END_PLAYER_ACTION, p.v != 0),
        ParamKey::EndTurn => set_flag(e, F_END_TURN, p.v != 0),
        ParamKey::CheckForgo => set_flag(e, F_CHECK_FORGO, p.v != 0),
        ParamKey::BloodLustAction => {
            if p.v < NONE as i32 || p.v >= i16::MAX as i32 {
                debug_assert!(false, "a BLOOD_LUST_ACTION off the action codes");
                return Recv::Unknown;
            }
            e.p[BLOODLUST_ACTION] = p.v as i16 + 1;
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{stat, Position, SkillSet};

    const FOULER: u8 = 2;

    fn ctx() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.g.defender = 40;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(STANDING | BIT_ACTIVE));
        c.pos.players[FOULER as usize].stats[stat::MA] = 6;
        c.pos.acting.slot = FOULER;
        c.pos.acting.action = Some(PlayerAction::Foul);
        c.pos.acting.set_flag(ap::HAS_FOULED, true);
        c
    }

    fn pushed(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, StepId, usize) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        let first = fx.pushed().first().map(|s| s.step).unwrap_or(StepId::EndFouling);
        (flow, first, fx.pushed().len())
    }

    /// `the_fouled_defender_is_cleared_from_the_switch_on`; the EndPlayerAction sequence is
    /// pushed with the step's flags.
    /// engine: step_end_fouling.rs::set_parameter_end_turn
    /// engine: step_end_fouling.rs::set_parameter_check_forgo
    /// engine: step_end_fouling.rs::set_parameter_end_player_action
    #[test]
    fn the_defender_is_cleared_and_the_action_ends() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::EndFouling);
        for key in [ParamKey::EndTurn, ParamKey::CheckForgo, ParamKey::EndPlayerAction] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Consumed);
        }
        assert_eq!(e.p[FLAGS], F_END_TURN | F_CHECK_FORGO | F_END_PLAYER_ACTION);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut want = Box::new(Fx::new());
        seqs::end_player_action(
            &mut want,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: true, check_forgo: true },
        );
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: 3 }), Recv::Pass);
    }

    /// Quick Foul (`canMoveAfterFoul`): the fouler goes on as a MOVE action through a Select
    /// sequence; not when the turn ends, and not without the skill.
    #[test]
    fn a_quick_foul_goes_on_moving() {
        let mut c = ctx();
        let (flow, first, _) = pushed(&mut c, &mut Entry::new(StepId::EndFouling));
        assert_eq!((flow, first), (Flow::Next, StepId::PlaceCarriedPlayer));
        let mut skills = SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::QuickFoul);
        let mut c = ctx();
        c.pos.players[FOULER as usize].set_skills(skills);
        assert!(c.pos.players[FOULER as usize].has_prop(prop::CAN_MOVE_AFTER_FOUL));
        let (flow, first, _) = pushed(&mut c, &mut Entry::new(StepId::EndFouling));
        assert_eq!((flow, first), (Flow::Next, StepId::InitSelecting));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(c.pos.acting.flag(ap::MOVE_AFTER_FOUL));
        let mut c = ctx();
        c.pos.players[FOULER as usize].set_skills(skills);
        let mut e = Entry::new(StepId::EndFouling);
        set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 });
        assert_eq!(pushed(&mut c, &mut e).1, StepId::PlaceCarriedPlayer);
    }

    /// engine: step_end_fouling.rs::set_parameter_bloodlust_action; the Blood Lust continuation
    /// (StepEndFouling :101-113): the action changed to the Blood Lust action, the Move sequence,
    /// `hasFouled` cleared. A cleared action is the plain end.
    #[test]
    fn a_blood_lust_action_moves_on() {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let mut e = Entry::new(StepId::EndFouling);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 }), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::move_(&mut want, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(!c.pos.acting.flag(ap::HAS_FOULED));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut c = ctx();
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: NONE as i32 }), Recv::Consumed);
        assert_eq!(e.p[BLOODLUST_ACTION], 0);
        assert_eq!(pushed(&mut c, &mut e).0, Flow::Next);
    }
}
