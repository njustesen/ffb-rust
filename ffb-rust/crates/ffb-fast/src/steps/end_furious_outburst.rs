//! bb2025 `StepEndFuriousOutburst` (12-26): `ffb-engine/src/step/bb2025/step_end_furious_outburst.rs`.
//!
//! `execute_step`: the selected player of the target selection is no longer the stab target,
//! the target selection goes; when the acting player has acted, his unused skill of the
//! property is marked used and the team's blitz is used; the EndPlayerAction sequence (feeding
//! allowed, the action ended, END_TURN and CHECK_FORGO as received), the next step. Any command
//! runs it again.
//!
//! No target selection (JD-006): the step waits without a prompt, as the engine (m37 round 6).
//!
//! Unported (class a): several skills of the property or the property through a temporary one.
//!
//! Payload: END_TURN, CHECK_FORGO.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll;
use crate::rules::{Action, Ctx};
use crate::seqs;
use crate::stack::Entry;
use crate::steps::furious_outburst::selected;
use crate::steps::Field;

pub const END_TURN: usize = 0;
pub const CHECK_FORGO: usize = 1;

pub const FIELDS: &[Field] = &[Field::flag("endTurn", END_TURN), Field::flag("checkForgo", CHECK_FORGO)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if pos.target.is_none() {
        // JD-006 (m37 round 6, ported as the engine's default): no target selection, the step
        // waits without a prompt and touches nothing (Java's NullPointerException; the game
        // stops, as JD-002's referee).
        return Flow::Continue;
    }
    let slot = pos.acting.slot;
    let property = prop::CAN_TELEPORT_BEFORE_AND_AFTER_AV_ROLL_ATTACK;
    let acted = crate::acting::acted(pos);
    let skill = if acted && slot != NO_SLOT && reroll::has_unused_skill_with(pos, slot, property) {
        match reroll::only_skill_with(pos, slot, property) {
            Some(Some(s)) => Some(s),
            // (a) An unused skill with the property is there, and one skill holds it.
            _ => {
                debug_assert!(false, "an unused teleport skill that is not found");
                return Flow::Unported;
            }
        }
    } else {
        None
    };
    let t = selected(pos);
    if t != NO_SLOT {
        if let Some(state) = pos.board.state(t) {
            pos.board.set_state(t, state.change_selected_stab_target(false));
        }
    }
    pos.target = None;
    if acted {
        if let Some(s) = skill {
            reroll::mark_skill_used(pos, slot, s);
        }
        pos.set_blitz_used(true);
    }
    seqs::end_player_action(
        fx,
        &seqs::EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: e.p[END_TURN] != 0,
            check_forgo: e.p[CHECK_FORGO] != 0,
        },
    );
    Flow::Next
}

/// `handle_command`: `execute_step`, whatever the command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
}

/// `set_parameter`: END_TURN (not consumed) and CHECK_FORGO (consumed).
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => {
            e.p[END_TURN] = (p.v != 0) as i16;
            Recv::Pass
        }
        ParamKey::CheckForgo => {
            e.p[CHECK_FORGO] = (p.v != 0) as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}
