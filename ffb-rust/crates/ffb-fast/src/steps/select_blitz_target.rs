//! bb2025 `StepSelectBlitzTarget`: `ffb-engine/src/step/bb2025/step_select_blitz_target.rs`, the
//! first step of the SelectBlitzTarget sequence.
//!
//! Ported: the end of the turn or of the action (the stack is cleared, the EndPlayerAction
//! sequence pushed); no selection yet (nobody can be blocked: the selection is skipped; else the
//! turn mode becomes SELECT_BLITZ_TARGET and the step waits); the acting player selected (the
//! selection is cancelled, or the step waits for the confirmation of a player who has acted);
//! an opponent selected (he is marked, the target selection is made, committed when the acting
//! player has acted, and the folded blitz target is set).
//!
//! Unported: the commands other than the selection and the end of the turn (a skill, the team
//! mate's wisdom, the confirmation, a changed declaration); a Squig Rage player wherever the
//! engine asks the service; a player who can carry a partner cancelling the selection.
//!
//! Payload: the label, the selected player (slot + 1, 0 = none), end player action, end turn,
//! confirmed, check forgo. The used skill has no word.

use crate::acting::acted;
use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ts, Position, TargetSel};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
/// `selected_player_id`: slot + 1, 0 = none.
pub const SELECTED: usize = 1;
pub const END_PLAYER_ACTION: usize = 2;
pub const END_TURN: usize = 3;
pub const CONFIRMED: usize = 4;
pub const CHECK_FORGO: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("playerId", SELECTED, FieldKind::Player, 0).plus_one(),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("endTurn", END_TURN),
    Field::flag("confirmed", CONFIRMED),
    Field::flag("checkForgo", CHECK_FORGO),
];
pub const UNSET: &[&str] = &["skill"];

/// `has_standing_opponents`: any player of the team that is not playing, on the pitch, whose
/// state can be blocked.
fn has_standing_opponents(pos: &Position) -> bool {
    let mut s = 0;
    while s < SLOTS {
        let o = s as Slot;
        s += 1;
        if pos.is_active_team(o) {
            continue;
        }
        let c = pos.board.coord(o);
        if c.is_some() && c.is_on_pitch() && pos.board.state(o).is_some_and(|ps| ps.can_be_blocked()) {
            return true;
        }
    }
    false
}

/// `game.set_turn_mode(last_turn_mode)` when there is a last turn mode.
fn restore_turn_mode(pos: &mut Position) {
    if let Some(last) = pos.g.last_turn_mode {
        set_turn_mode(pos, last);
    }
}

/// `declared_action_change::has_acted_apart_from_roll`: `acted()` for a player without the
/// Squig Rage roll; with it the service is asked, which is not ported.
fn has_acted_apart_from_roll(pos: &Position) -> Option<bool> {
    let slot = pos.acting.slot;
    if slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return None;
    }
    Some(acted(pos))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[END_PLAYER_ACTION] != 0 || e.p[END_TURN] != 0 {
        restore_turn_mode(pos);
        fx.clear_stack();
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: true,
                end_turn: e.p[END_TURN] != 0,
                check_forgo: e.p[CHECK_FORGO] != 0,
            },
        );
        return Flow::Next;
    }
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    if e.p[SELECTED] == 0 {
        if !has_standing_opponents(pos) {
            pos.target = Some(TargetSel { status: ts::SKIPPED, ..TargetSel::NEW });
            return Flow::Next;
        }
        if pos.g.turn_mode != TurnMode::SelectBlitzTarget {
            // The engine writes the last turn mode itself before the setter; with no turn mode
            // the two differ.
            if pos.g.turn_mode_null {
                return Flow::Unported;
            }
            set_turn_mode(pos, TurnMode::SelectBlitzTarget);
        }
        return Flow::Continue;
    }
    let selected = (e.p[SELECTED] - 1) as Slot;
    if selected == acting {
        // The withdrawal after a Squig Rage roll, and `has_acted_apart_from_roll`.
        let Some(has_acted) = has_acted_apart_from_roll(pos) else { return Flow::Unported };
        if has_acted && e.p[CONFIRMED] == 0 {
            // The confirmation dialog.
            return Flow::Continue;
        }
        // A carried partner is put back first.
        if pos.players[acting as usize].has_prop(prop::CAN_CARRY_PARTNER) {
            return Flow::Unported;
        }
        restore_turn_mode(pos);
        pos.target = Some(TargetSel { status: ts::CANCELED, ..TargetSel::NEW });
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    }
    // Only a player of the other team is a target.
    if pos.is_active_team(selected) {
        return Flow::Continue;
    }
    let Some(has_acted) = has_acted_apart_from_roll(pos) else { return Flow::Unported };
    restore_turn_mode(pos);
    if let Some(state) = pos.board.state(selected) {
        pos.board.set_state(selected, state.change_selected_blitz_target(true));
    }
    // No used skill is held (`UNSET`).
    pos.target = Some(TargetSel { status: ts::SELECTED, selected, committed: has_acted, ..TargetSel::NEW });
    pos.folded_blitz_target = selected;
    Flow::Next
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a >= SLOTS as i16 {
                return Flow::Unported;
            }
            e.p[SELECTED] = a.a + 1;
        }
        act::END_TURN => {
            e.p[END_TURN] = 1;
            e.p[CHECK_FORGO] = 1;
        }
        _ => return Flow::Unported,
    }
    start(ctx, e, fx)
}

/// `set_parameter` with `consumes_parameter`: END_PLAYER_ACTION alone is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => e.p[END_TURN] = (p.v != 0) as i16,
        ParamKey::EndPlayerAction => {
            e.p[END_PLAYER_ACTION] = (p.v != 0) as i16;
            return Recv::Consumed;
        }
        ParamKey::CheckForgo => e.p[CHECK_FORGO] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_SELECTED_BLITZ_TARGET, MOVING, PRONE, STANDING};
    use crate::state::ap;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The blitzer on (5, 5), an opponent far away on (15, 7).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.turn_mode_null = false;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(15, 7));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::SelectBlitzTarget).with(GOTO_ON_END, Label::END_BLITZING as i16)
    }

    fn select(c: &mut Ctx<SeededDice>, e: &mut Entry, slot: Slot) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::SELECT_PLAYER, slot as i16, 0), &mut fx);
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `no_selection_with_a_standing_opponent_waits`: the turn mode is SELECT_BLITZ_TARGET, the
    /// mode before it the last one; a second start changes nothing.
    #[test]
    fn with_an_opponent_to_blitz_the_step_waits() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::SelectBlitzTarget, Some(TurnMode::Regular)));
        assert!(c.pos.target.is_none());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::SelectBlitzTarget, Some(TurnMode::Regular)));
        assert_eq!(e, step());
    }

    /// `no_standing_opponent_skips_the_selection`: a prone opponent, or one off the pitch.
    #[test]
    fn with_nobody_to_blitz_the_selection_is_skipped() {
        let mut c = game();
        c.pos.board.set_state(DEF, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::SKIPPED, ..TargetSel::NEW }));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        assert_eq!(c.pos.folded_blitz_target, NO_SLOT);
    }

    /// `selecting_an_opponent_makes_the_target_selection`: the opponent is marked, the selection
    /// is SELECTED and not committed, the turn mode is back, the folded target is set.
    #[test]
    fn an_opponent_becomes_the_target() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW }));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE | BIT_SELECTED_BLITZ_TARGET)));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::SelectBlitzTarget)));
        assert_eq!(c.pos.folded_blitz_target, DEF);
        assert_eq!(e.p[SELECTED], DEF as i16 + 1);
        // A player who has acted commits the selection at once.
        let mut c = game();
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(select(&mut c, &mut step(), DEF), Flow::Next);
        assert!(c.pos.target.unwrap().committed);
    }

    /// `selecting_a_team_mate_waits`: nothing changes.
    #[test]
    fn a_team_mate_is_no_target() {
        let mut c = game();
        c.pos.board.set_coord(2, Coord::new(6, 6));
        c.pos.board.set_state(2, PState(STANDING | BIT_ACTIVE));
        assert_eq!(select(&mut c, &mut step(), 2), Flow::Continue);
        assert!(c.pos.target.is_none());
        assert_eq!(c.pos.board.state(2), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// `selecting_the_acting_player_cancels`: the selection is CANCELED and the step jumps to
    /// its label; a player who has acted is asked to confirm first.
    #[test]
    fn the_acting_player_cancels_the_selection() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, ATT), Flow::Goto(Label::END_BLITZING));
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::CANCELED, ..TargetSel::NEW }));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut c = game();
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(select(&mut c, &mut step(), ATT), Flow::Continue);
        assert!(c.pos.target.is_none());
        assert_eq!(select(&mut c, &mut step().with(CONFIRMED, 1), ATT), Flow::Goto(Label::END_BLITZING));
    }

    /// `end_turn_command_clears_the_stack_and_ends_the_action`: the turn mode is back, the
    /// EndPlayerAction sequence (no feeding) ends the turn with the forgo check.
    #[test]
    fn the_end_of_the_turn_ends_the_action() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Next);
        assert_eq!((e.p[END_TURN], e.p[CHECK_FORGO]), (1, 1));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut want = Box::new(Fx::new());
        seqs::end_player_action(
            &mut want,
            &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn: true, check_forgo: true },
        );
        assert_eq!(fx.pushed(), want.pushed());
        assert!(c.pos.target.is_none());
    }

    /// `set_parameter`: END_TURN, CHECK_FORGO and the label are stored, END_PLAYER_ACTION is
    /// stored and consumed.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::SelectBlitzTarget);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(give(ParamKey::CheckForgo, 1), Recv::Pass);
        assert_eq!(give(ParamKey::GotoLabelOnEnd, Label::END_BLITZING as i32), Recv::Pass);
        assert_eq!(give(ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::BlockDefenderId, 3), Recv::Pass);
        assert_eq!(e.p, [Label::END_BLITZING as i16, 0, 1, 1, 0, 1]);
    }

    /// A command the step does not hold is unported and changes nothing.
    #[test]
    fn other_commands_are_unported() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Unported);
        assert_eq!(e, step());
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
    }
}
