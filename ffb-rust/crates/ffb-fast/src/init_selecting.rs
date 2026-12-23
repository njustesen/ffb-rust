//! bb2025 `StepInitSelecting` (F6.2): `ffb-engine/src/step/bb2025/shared/step_init_selecting.rs`.
//!
//! Ported: `start` (the continuation and retire gate), the declaration of a plain MOVE
//! (`Action::ActivatePlayer` with `PlayerActionChoice::Move`), the path of a parked player
//! (`Action::Move`), the deselect (`Action::EndPlayerAction`), `Action::EndTurn`, and
//! `execute_step` for the end of the turn, the end of the action and a MOVE dispatch; the
//! declaration of a plain BLOCK with its folded defender (`act::ACTIVATE_BLOCK`) and its
//! dispatch. Every other command and dispatch reports itself unported.
//!
//! Payload: the label to go to at the end, the action to dispatch ([`NO_ACTION`] = none), end
//! turn, end player action, force goto on dispatch (the five fields of the engine step's JSON).
//! The engine step's other fields live for one command only or belong to states that are not
//! entered (a chosen blitz target).

use crate::acting::Unported;
use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::limits;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_pass_block, trim_unsafe_move_stack};
use crate::props::prop;
use crate::pstate::MOVING;
use crate::rules::{act, Action, Ctx};
use crate::select::{apply_moving_activation_updates, change_player_action, check_for_staller};
use crate::stack::Entry;
use crate::state::{ap, stat, Acting, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_END: usize = 0;
pub const DISPATCH: usize = 1;
pub const END_TURN: usize = 2;
pub const END_PLAYER_ACTION: usize = 3;
pub const FORCE_GOTO: usize = 4;
/// `dispatch_player_action == None`.
pub const NO_ACTION: i16 = 0;
/// The DISPATCH word of an action: its discriminant + 1, so a fresh entry holds none.
pub const fn dispatch_word(a: PlayerAction) -> i16 {
    a as i16 + 1
}

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("dispatchPlayerAction", DISPATCH, FieldKind::PlayerAction, NO_ACTION).plus_one(),
    Field::flag("endTurn", END_TURN),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("forceGotoOnDispatch", FORCE_GOTO),
];
pub const UNSET: &[&str] = &[];

/// `interrupted_by_dump_off` (DUMP_OFF_PASS_BLOCK on): the moving player of a pass block is the
/// one a dump-off interrupted, and cannot be selected.
pub fn interrupted_by_dump_off(pos: &Position, slot: Slot) -> bool {
    is_pass_block(pos.g.turn_mode) && pos.board.state(slot).is_some_and(|ps| ps.base() == MOVING)
}

/// Squig Rage state (`SquigRageService`) is not carried: a rage player is unported wherever the
/// engine asks the service.
fn rage_player(pos: &Position) -> bool {
    let s = pos.acting.slot;
    s != NO_SLOT && pos.players[s as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION)
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // The blitz continuation needs the target selection, which is not carried.
    if pos.acting.action == Some(PlayerAction::BlitzMove) {
        return Flow::Unported;
    }
    // `start_after_blitz_continuation`
    let acted = pos.acting.flag(ap::ACTED);
    let has_player = pos.acting.slot != NO_SLOT;
    if (pos.acting.flag(ap::HAS_FOULED) || pos.acting.flag(ap::MOVE_AFTER_FOUL))
        && pos.acting.action == Some(PlayerAction::Move)
        && has_player
    {
        pos.acting.set_flag(ap::MOVE_AFTER_FOUL, false);
        return Flow::Continue;
    }
    if rage_player(pos) {
        return Flow::Unported;
    }
    if !acted && has_player {
        match pos.acting.action {
            // The pass window and the multiple block window: the step waits.
            Some(PlayerAction::PassMove) | Some(PlayerAction::MultipleBlock) => return Flow::Continue,
            Some(PlayerAction::Move) => {
                e.p[DISPATCH] = dispatch_word(PlayerAction::Move);
                return execute_step(pos, e, fx, NO_PLAYER);
            }
            _ => {}
        }
    }
    if has_player {
        if acted {
            let slot = pos.acting.slot;
            pos.active_turn().mark_acted(slot);
        }
        // `ActingPlayer::clear`
        pos.acting = Acting::NONE;
    }
    Flow::Continue
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::ACTIVATE => activate(&mut ctx.pos, e, a.a as Slot, PlayerAction::from_u8(a.b as u8)),
        act::ACTIVATE_BLOCK => activate_block(&mut ctx.pos, e, fx, a.a as Slot, a.b),
        act::MOVE if !a.path.is_empty() => {
            // `Action::Move { path }`: dispatch MOVE, publish the trimmed path and its start.
            let pos = &mut ctx.pos;
            let from = if pos.acting.slot == NO_SLOT { crate::geom::Coord::NONE } else { pos.board.coord(pos.acting.slot) };
            e.p[DISPATCH] = dispatch_word(PlayerAction::Move);
            let path = match trim_unsafe_move_stack(pos, from, &a.path, pos.acting.flag(ap::JUMPING)) {
                Ok(p) => p,
                Err(Unported(_)) => return Flow::Unported,
            };
            let flow = execute_step(pos, e, fx, NO_PLAYER);
            if flow == Flow::Unported {
                return flow;
            }
            ctx.path = path;
            fx.publish(ParamKey::MoveStack, path.len() as i32);
            if from.is_some() {
                fx.publish(ParamKey::MoveStart, from.pack() as i32);
            }
            flow
        }
        act::END_TURN => {
            if rage_player(&ctx.pos) {
                return Flow::Unported;
            }
            e.p[END_TURN] = 1;
            execute_step(&mut ctx.pos, e, fx, NO_PLAYER)
        }
        act::END_PLAYER_ACTION => {
            if rage_player(&ctx.pos) {
                return Flow::Unported;
            }
            deselect(&mut ctx.pos, e, fx)
        }
        _ => Flow::Unported,
    }
}

/// `deselect`: the acting player's action is given up. With a target selection (not carried)
/// a blitz or gaze would be handed back; the Incorporeal enhancement and a carried partner are
/// unported.
fn deselect(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = pos.acting.slot;
    // `skip_inactive_selection`
    if slot == NO_SLOT {
        return Flow::Continue;
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_AVOID_DODGING) || p.has_prop(prop::CAN_CARRY_PARTNER) {
        return Flow::Unported;
    }
    pos.g.stalling = false;
    e.p[END_PLAYER_ACTION] = 1;
    execute_step(pos, e, fx, NO_PLAYER)
}

/// The `Action::ActivatePlayer` arm for `PlayerActionChoice::Block` with its folded defender
/// (`NO_PLAYER` for none): the action is dispatched at once (`forceGotoOnDispatch`), the
/// defender rides to EndSelecting as BLOCK_DEFENDER_ID, and with a defender the Select
/// sequence's jump is told to skip the stand-up (USE_ALTERNATE_LABEL).
fn activate_block(pos: &mut Position, e: &mut Entry, fx: &mut Fx, slot: Slot, defender: i16) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    if !selectable || !limits::allows(pos, slot, Some(PlayerAction::Block)) {
        return Flow::Continue;
    }
    // `passState.reset()`: not carried (see `plain_move`).
    if change_player_action(pos, slot, PlayerAction::Block, false).is_err() {
        return Flow::Unported;
    }
    e.p[FORCE_GOTO] = 1;
    e.p[DISPATCH] = dispatch_word(PlayerAction::Block);
    if defender == NO_PLAYER {
        pos.acting.set_flag(ap::STANDING_UP, false);
    }
    if apply_moving_activation_updates(pos, slot, PlayerAction::Block).is_err() || check_for_staller(pos).is_err() {
        return Flow::Unported;
    }
    let flow = execute_step(pos, e, fx, defender);
    if flow != Flow::Unported && defender != NO_PLAYER {
        fx.publish(ParamKey::UseAlternateLabel, 1);
    }
    flow
}

/// The `Action::ActivatePlayer` arm for a choice that declares `declared` and nothing else.
fn activate(pos: &mut Position, e: &mut Entry, slot: Slot, declared: PlayerAction) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    // `skip_inactive_selection`: nothing changes, the step waits again.
    if !selectable || !limits::allows(pos, slot, Some(declared)) {
        return Flow::Continue;
    }
    if declared != PlayerAction::Move {
        return Flow::Unported;
    }
    match plain_move(pos, e, slot) {
        Ok(()) => Flow::Continue,
        Err(Unported(_)) => Flow::Unported,
    }
}

/// A plain MOVE declaration parks: no dispatch, the stalling check, the stand-up movement and
/// the move squares; the step then waits for the path or the deselect.
fn plain_move(pos: &mut Position, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    // `passState.reset()` (original bombardier, two bombs): pass state is not carried, and a
    // position that has it set is not entered.
    change_player_action(pos, slot, PlayerAction::Move, false)?;
    e.p[FORCE_GOTO] = 0;
    e.p[DISPATCH] = NO_ACTION;
    check_for_staller(pos)?;
    apply_moving_activation_updates(pos, slot, PlayerAction::Move)
}

/// `legal_move_targets(game, player).is_empty()`: no free square next to the player, or the
/// move and both rushes are spent.
fn no_step(pos: &Position, slot: Slot) -> Result<bool, Unported> {
    let start = pos.board.coord(slot);
    if start.is_none() {
        return Ok(true);
    }
    let ma = pos.players[slot as usize].stats[stat::MA] as i16;
    if pos.acting.current_move >= ma + 2 {
        return Ok(true);
    }
    if pos.acting.flag(ap::JUMPING) {
        return Err(Unported("jump targets"));
    }
    Ok(!start.neighbours().iter().any(|n| n.is_on_pitch() && pos.board.player_at(*n) == NO_SLOT))
}

/// `execute_step`. `target`: the folded target of the command that runs it (`folded_target`),
/// `NO_PLAYER` for none.
fn execute_step(pos: &mut Position, e: &mut Entry, fx: &mut Fx, target: i16) -> Flow {
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    if pos.g.timeout_enforced && e.p[END_TURN] == 0 {
        fx.publish(ParamKey::CheckForgo, 1);
        fx.publish(ParamKey::EndTurn, 1);
        return Flow::Goto(label);
    }
    if e.p[END_TURN] != 0 {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CheckForgo, 1);
        return Flow::Goto(label);
    }
    if e.p[END_PLAYER_ACTION] != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    let slot = pos.acting.slot;
    if e.p[DISPATCH] != NO_ACTION && slot != NO_SLOT {
        let standing_up = pos.acting.flag(ap::STANDING_UP);
        if e.p[DISPATCH] == dispatch_word(PlayerAction::Block) {
            // The block kind of a declared BLOCK is chosen at the block in BB2025
            // (`client_block_alternative` is none): the defender is the only parameter.
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Block as i32);
            if target != NO_PLAYER {
                fx.publish(ParamKey::BlockDefenderId, target as i32);
            }
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        if e.p[DISPATCH] != dispatch_word(PlayerAction::Move) {
            return Flow::Unported;
        }
        // A pinned player that can gaze is turned back into the Select wait by EndSelecting.
        let pinned = pos.board.state(slot).is_some_and(|ps| ps.is_pinned());
        if pinned && pos.players[slot as usize].has_prop(prop::INFLICTS_CONFUSION) {
            return Flow::Unported;
        }
        if standing_up {
            match no_step(pos, slot) {
                Ok(true) => {
                    fx.publish(ParamKey::EndPlayerAction, 1);
                    return Flow::Goto(label);
                }
                Ok(false) => {}
                Err(Unported(_)) => return Flow::Unported,
            }
        }
        fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Move as i32);
        // A prone player runs the Select sequence's activation and stand-up first.
        return if standing_up { Flow::Next } else { Flow::Goto(label) };
    }
    // Waiting: a parked MOVE waits for its path, anything else for an activation.
    Flow::Continue
}

/// `set_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
        ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = p.v as i16,
        // UpdatePersistence only queues a database update at `start`.
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.players[ATT as usize].stats[stat::MA] = 6;
        pos.players[ATT as usize].stats[stat::ST] = 3;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::InitSelecting).with(GOTO_ON_END, Label::END_SELECTING as i16)
    }

    fn declare(c: &mut Ctx<SeededDice>, e: &mut Entry, defender: i16) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::ACTIVATE_BLOCK, ATT as i16, defender), &mut fx);
        assert_eq!(c.dice.calls, 0);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// step_init_selecting.rs `activate_player_block_with_defender_dispatches`: the action is
    /// BLOCK, the dispatch and the defender are published, the step jumps to its label and the
    /// jump of the Select sequence is told to take its alternate label.
    #[test]
    fn a_block_with_its_defender_is_dispatched_at_once() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = declare(&mut c, &mut e, DEF as i16);
        assert_eq!(flow, Flow::Goto(Label::END_SELECTING));
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::Block)));
        assert_eq!(
            out,
            vec![
                (ParamKey::DispatchPlayerAction, PlayerAction::Block as i32),
                (ParamKey::BlockDefenderId, DEF as i32),
                (ParamKey::UseAlternateLabel, 1),
            ]
        );
        assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(PlayerAction::Block)));
    }

    /// `activate_player_block_without_defender`: no defender and no alternate label.
    #[test]
    fn a_block_without_a_defender_publishes_the_dispatch_only() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = declare(&mut c, &mut e, NO_PLAYER);
        assert_eq!(flow, Flow::Goto(Label::END_SELECTING));
        assert_eq!(out, vec![(ParamKey::DispatchPlayerAction, PlayerAction::Block as i32)]);
        assert!(!c.pos.acting.flag(ap::STANDING_UP));
    }

    /// `skip_inactive_selection`: a player who is not active, or of the other team, changes
    /// nothing and the step waits again.
    #[test]
    fn a_player_who_cannot_be_selected_is_skipped() {
        let mut c = game();
        c.pos.board.set_state(ATT, PState(PRONE));
        let mut e = step();
        let (flow, out) = declare(&mut c, &mut e, DEF as i16);
        assert_eq!(flow, Flow::Continue);
        assert!(out.is_empty());
        assert_eq!((c.pos.acting.slot, e), (NO_SLOT, step()));
        let mut fx = Box::new(Fx::new());
        let other = Action::new(act::ACTIVATE_BLOCK, DEF as i16, ATT as i16);
        assert_eq!(command(&mut c, &mut e, &other, &mut fx), Flow::Continue);
        assert_eq!(c.pos.acting.slot, NO_SLOT);
    }
}
