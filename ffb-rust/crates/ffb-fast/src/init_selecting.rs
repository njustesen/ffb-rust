//! bb2025 `StepInitSelecting` (F6.2): `ffb-engine/src/step/bb2025/shared/step_init_selecting.rs`.
//!
//! Ported: `start` (the continuation and retire gate), the declaration of a plain MOVE
//! (`Action::ActivatePlayer` with `PlayerActionChoice::Move`), the path of a parked player
//! (`Action::Move`), the deselect (`Action::EndPlayerAction`), `Action::EndTurn`, and
//! `execute_step` for the end of the turn, the end of the action and a MOVE dispatch; the
//! declaration of a plain BLOCK with its folded defender (`act::ACTIVATE_BLOCK`) and its
//! dispatch; a STAB or PROJECTILE_VOMIT declared with its defender (`act::ACTIVATE_WITH_TARGET`:
//! a BLOCK dispatch that carries USING_STAB / USING_VOMIT; the other block alternatives are
//! unported). The block kind of a
//! STAB, Chainsaw, Projectile Vomit, Breathe Fire or Chomp action is published with the
//! defender of a BLOCK or BLITZ dispatch. The blitz: its declaration (`Action::ActivatePlayer` with
//! `PlayerActionChoice::Blitz`: BLITZ_MOVE with a BLITZ_SELECT dispatch), the wait of the second
//! pass (BLITZ_MOVE with a target selection), the block that ends it (`Action::Block`: a BLITZ
//! dispatch with the folded blitz target, or BLOCK without a selection), `Action::BlitzMove`,
//! and the deselect that hands an unused blitz back. A PASS, HAND_OVER, THROW_TEAM_MATE or
//! KICK_TEAM_MATE declared without its target (`act::ACTIVATE`): the declaration, then the
//! action is given up at once (END_PLAYER_ACTION, the stalling mark reset). Every other command
//! and dispatch reports itself unported.
//!
//! A blitzer with an unused skill that adds a block die (Gored by the Bull): the engine asks
//! which block to throw (its pending flag, in no JSON, is `blitz_block_skill` again); the plain
//! block and the declined skill are the block of the target, the used skill is
//! [`use_add_block_die`] (12-25).
//!
//! Unported on the blitz: a blitz declared while a target selection exists; BLITZ_MOVE at `start` without a target selection;
//! the deselect of a gaze with a target selection.
//!
//! Payload: the label to go to at the end, the action to dispatch ([`NO_ACTION`] = none), end
//! turn, end player action, force goto on dispatch (the five fields of the engine step's JSON).
//! The engine step's other fields live for one command only.

use crate::acting::Unported;
use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
use crate::reroll;
use crate::geom::Coord;
use crate::limits;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::{is_pass_block, trim_unsafe_move_stack};
use crate::props::prop;
use crate::pstate::{MOVING, PRONE};
use crate::rules::{act, Action, Ctx};
use crate::select::{
    apply_moving_activation_updates, change_player_action, change_player_action_before_moving_updates, check_for_staller_rec,
};
use crate::stack::Entry;
#[cfg(test)]
use crate::state::stat;
use crate::state::{ap, Acting, Position};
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

/// The declaration's pass state (`CLIENT_ACTING_PLAYER`): a bomb declaration names the
/// bombardier (ALL_YOU_CAN_EAT also commits to two bombs), any other `passState.reset()`'s
/// bombardier and two-bomb flag. (`PlayerAction::is_bomb`: THROW_BOMB and ALL_YOU_CAN_EAT, which
/// delegates to it; a HAIL_MARY_BOMB is not.)
pub(crate) fn declare_pass_state(pos: &mut Position, slot: Slot, declared: PlayerAction) {
    if matches!(declared, PlayerAction::ThrowBomb | PlayerAction::AllYouCanEat) {
        pos.g.original_bombardier = slot;
        if declared == PlayerAction::AllYouCanEat {
            pos.g.throw_two_bombs = Some(true);
        }
    } else {
        pos.g.original_bombardier = NO_SLOT;
        pos.g.throw_two_bombs = None;
    }
}

/// Squig Rage state (`SquigRageService`) is not carried: a rage player is unported wherever the
/// engine asks the service.
pub(crate) fn rage_player(pos: &Position) -> bool {
    let s = pos.acting.slot;
    s != NO_SLOT && pos.players[s as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION)
}

/// `blitz_block_skill_prompt(game).is_some()`: the selection names a target and the acting
/// player has a skill that adds a block die, used neither by the player nor by the acting
/// player. The engine raises the choice at `start` when it holds and keeps
/// `blitz_block_skill_pending` until the answer; nothing changes the position between the two,
/// so the flag (in no JSON) is this test again.
pub(crate) fn blitz_block_skill(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.players[slot as usize].has_prop(prop::CAN_ADD_BLOCK_DIE) {
        return false;
    }
    match pos.target {
        Some(t) if t.is_selected() && t.selected != NO_SLOT => {}
        _ => return false,
    }
    let p = &pos.players[slot as usize];
    let mut i = 0;
    while i < crate::enums::SkillId::COUNT {
        let s = crate::enums::SkillId::ALL[i];
        i += 1;
        if p.has_skill(s)
            && crate::props::skill_props(s).has(prop::CAN_ADD_BLOCK_DIE)
            && !pos.used[slot as usize].has(s)
            && !pos.acting.used_skills.has(s)
        {
            return true;
        }
    }
    false
}

/// `ServerUtilBlock::dice_decoration_nr_of_dice` of the acting player against `target` on the
/// second pass of a blitz (BLITZ_MOVE): the number of block dice the decoration shows, `None`
/// without one. (The decorations are not held; this is what they would show.)
fn dice_decoration_nr_of_dice(pos: &Position, target: Slot) -> Option<i32> {
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT || target == NO_SLOT {
        return None;
    }
    let a = &pos.players[attacker as usize];
    let is_blitz = pos.acting.action == Some(PlayerAction::BlitzMove);
    if !(a.has_prop(prop::BLOCKS_DURING_MOVE) || (!pos.acting.flag(ap::HAS_BLOCKED) && is_blitz)) {
        return None;
    }
    let at = pos.board.coord(attacker);
    let tc = pos.board.coord(target);
    // `find_adjacent_blockable_players` of the other team.
    if !at.is_some()
        || !tc.is_some()
        || pos.board.player_at(tc) != target
        || crate::board::is_home_slot(target) == crate::board::is_home_slot(attacker)
        || !at.is_adjacent(tc)
        || !pos.board.state(target).is_some_and(|s| s.can_be_blocked())
    {
        return None;
    }
    match pos.target {
        Some(t) if t.is_selected() && t.selected != target => return None,
        _ => {}
    }
    if pos.g.last_defender == target {
        return None;
    }
    if a.has_prop(prop::NEEDS_NO_DICE_DECORATIONS) {
        return Some(0);
    }
    let mut n = crate::steps::block_roll::total_block_dice_against(pos, target, false, false);
    let added = pos.target.is_some_and(|t| {
        let mut i = 0;
        while i < SkillId::COUNT {
            let s = SkillId::ALL[i];
            i += 1;
            if t.used_skills.has(s) && crate::props::skill_props(s).has(prop::CAN_ADD_BLOCK_DIE) {
                return true;
            }
        }
        false
    });
    if added && (n == 1 || n == 2) {
        n += 1;
    }
    Some(n)
}

/// The CLIENT_USE_SKILL arm of a `canAddBlockDie` skill (Gored by the Bull) on the second pass
/// of a blitz, after the block choice (bb2025 :378-398, `add_block_die_check`): with the skill
/// unused, a target next to the blitzer whose decoration shows 1 or 2 dice (3 when the target
/// can move before being blocked) gets the skill into the selection's used skills (the block
/// roll adds the die and marks it); either way BLITZ is dispatched with the selected target,
/// then BLOCK_DEFENDER_ID, USING_STAB, USING_CHAINSAW, USING_VOMIT and USE_ALTERNATE_LABEL
/// (false) are published. Not carried: the dice decorations.
///
/// Unported: a skill without the property, or one the player does not hold unused (the engine
/// then runs `execute_step` with nothing to dispatch); a player whose properties send the
/// command to the Hail Mary or Dodge-avoiding arm first (`canGainHailMary`,
/// `canAvoidDodging`, read from the player, not from the skill).
fn use_add_block_die<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx, skill: i16) -> Flow {
    if skill < 0 || skill as usize >= SkillId::COUNT {
        return Flow::Unported;
    }
    let skill = SkillId::ALL[skill as usize];
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    if !crate::props::skill_props(skill).has(prop::CAN_ADD_BLOCK_DIE)
        || p.has_prop(prop::CAN_GAIN_HAIL_MARY)
        || p.has_prop(prop::CAN_AVOID_DODGING)
        || crate::props::skill_props(skill).has(prop::CAN_IGNORE_JUMP_MODIFIERS)
    {
        return Flow::Unported;
    }
    if !(p.has_skill(skill) && !pos.used[slot as usize].has(skill) && !pos.acting.used_skills.has(skill)) {
        return Flow::Unported;
    }
    let Some(t) = pos.target else { return Flow::Unported };
    let target = t.selected;
    if target == NO_SLOT {
        return Flow::Unported;
    }
    let can_move_first = crate::reroll::has_unused_skill_with(pos, target, prop::CAN_MOVE_BEFORE_BEING_BLOCKED);
    let dice_ok = match dice_decoration_nr_of_dice(pos, target) {
        Some(n) => n == 1 || n == 2 || (n == 3 && can_move_first),
        None => false,
    };
    let at = pos.board.coord(slot);
    let tc = pos.board.coord(target);
    if dice_ok && at.is_some() && tc.is_some() && tc.is_adjacent(at) {
        if let Some(t) = pos.target.as_mut() {
            t.used_skills.insert(skill);
        }
        // `ReportSkillUse(no player, skill, true, ADD_BLOCK_DIE)` (the engine adds it to the
        // selection only when there is one, which `pos.target` is here).
        if D::RECORDS {
            use crate::report::{su, Rep};
            dice.report(Rep::SkillUse { slot: NO_SLOT, skill, used: true, use_: su::ADD_BLOCK_DIE, null_skill: false });
        }
    }
    e.p[DISPATCH] = dispatch_word(PlayerAction::Blitz);
    let flow = execute_step(pos, e, fx, NO_PLAYER, true);
    if flow == Flow::Unported {
        return flow;
    }
    fx.publish(ParamKey::BlockDefenderId, target as i32);
    fx.publish(ParamKey::UsingStab, 0);
    fx.publish(ParamKey::UsingChainsaw, 0);
    fx.publish(ParamKey::UsingVomit, 0);
    fx.publish(ParamKey::UseAlternateLabel, 0);
    flow
}

/// The second pass of a blitz: BLITZ_MOVE with a target selection.
pub(crate) fn blitz_wait(pos: &Position) -> bool {
    pos.acting.action == Some(PlayerAction::BlitzMove) && pos.target.is_some()
}

/// `PlayerAction::is_blitzing`.
fn is_blitzing(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Blitz
            | PlayerAction::BlitzSelect
            | PlayerAction::BlitzMove
            | PlayerAction::PutridRegurgitationMove
            | PlayerAction::KickEmBlitz
    )
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // The second pass of a blitz waits for the block or the move, whatever the player has done.
    if blitz_wait(pos) {
        // With a skill that adds a block die the engine asks which block to throw
        // (`blitz_block_skill_pending`, see `blitz_block_skill`); either way the step waits.
        return Flow::Continue;
    }
    // (m37 r9) BLITZ_MOVE without a target selection is no continuation: the engine falls through
    // to `start_after_blitz_continuation`, where no arm names BLITZ_MOVE (the acting player is
    // retired, marked acted if he did anything).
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
        debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    if !acted && has_player {
        match pos.acting.action {
            // The pass window and the multiple block window: the step waits.
            Some(PlayerAction::PassMove) | Some(PlayerAction::MultipleBlock) => return Flow::Continue,
            Some(PlayerAction::Move) => {
                e.p[DISPATCH] = dispatch_word(PlayerAction::Move);
                return execute_step(pos, e, fx, NO_PLAYER, false);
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
    // `BlockCommandValidator::refuses`: a block that names the acting player is not handled.
    if a.kind == act::BLOCK && ctx.pos.acting.slot != NO_SLOT && a.a == ctx.pos.acting.slot as i16 {
        return Flow::Continue;
    }
    // The answer to the block choice of `start` (`blitz_block_skill_pending`): declining the
    // skill is the plain block of the selected target; using it adds the die in the block roll,
    // which is not ported. Any other command leaves the question open and is handled as usual.
    let mut plain_block_of = NO_SLOT;
    if blitz_wait(&ctx.pos) && blitz_block_skill(&ctx.pos) && a.kind == act::USE_SKILL {
        if a.a != 0 {
            if rage_player(&ctx.pos) {
                return Flow::Unported;
            }
            ctx.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, false);
            return use_add_block_die(&mut ctx.pos, &mut ctx.dice, e, fx, a.b);
        }
        plain_block_of = ctx.pos.target.map_or(NO_SLOT, |t| t.selected);
    }
    if blitz_wait(&ctx.pos) {
        // Only the commands the second pass is known to take are ported. A selection the
        // engine step has no arm for runs `execute_step` with nothing to dispatch.
        if plain_block_of == NO_SLOT
            && !matches!(
                a.kind,
                act::BLOCK
                    | act::MOVE
                    | act::BLITZ_MOVE
                    | act::END_PLAYER_ACTION
                    | act::END_TURN
                    | act::SELECT_PLAYER
                    | act::SELECT_NONE
                    | act::ACKNOWLEDGE
            )
        {
            return Flow::Unported;
        }
        if rage_player(&ctx.pos) {
            return Flow::Unported;
        }
        // The first command of the second pass settles the Blood Lust discard.
        ctx.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, false);
    } else if ctx.pos.target.is_some() && a.kind != act::ACTIVATE {
        // A target selection outside the second pass of a blitz: only the blitz declaration
        // looks at it (and refuses).
        return Flow::Unported;
    }
    // The declined skill: `client_block` of the selected target, as `Action::Block` sends it.
    let plain;
    let a = if plain_block_of != NO_SLOT {
        plain = Action::new(act::BLOCK, plain_block_of as i16, 0);
        &plain
    } else {
        a
    };
    match a.kind {
        // A selection in the second pass of a blitz: no arm, `execute_step` with no dispatch.
        act::SELECT_PLAYER | act::SELECT_NONE if blitz_wait(&ctx.pos) => execute_step(&mut ctx.pos, e, fx, NO_PLAYER, false),
        // (m37 r14) CLIENT_CONFIRM in the second pass of a blitz (bb2025 StepInitSelecting
        // :103-106, the engine's `Action::Acknowledge` while the confirmation dialog of
        // `deselect` is up): the action ends. Another acknowledgement has no arm: `execute_step`
        // with no dispatch.
        act::ACKNOWLEDGE if blitz_wait(&ctx.pos) => {
            // The confirm (the agents send it only to the dialog's prompt); an acknowledgement
            // with the dialog closed takes the engine's other arms: not ported.
            if !confirm_open(&ctx.pos) {
                return Flow::Unported;
            }
            e.p[END_PLAYER_ACTION] = 1;
            execute_step(&mut ctx.pos, e, fx, NO_PLAYER, false)
        }
        act::ACTIVATE => activate(&mut ctx.pos, &mut ctx.dice, e, fx, a.a as Slot, PlayerAction::from_u8(a.b as u8)),
        act::ACTIVATE_BLOCK => activate_block(&mut ctx.pos, &mut ctx.dice, e, fx, a.a as Slot, a.b),
        act::ACTIVATE_SKILL_MOVE => {
            if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
                return Flow::Unported;
            }
            activate_skill_move(&mut ctx.pos, &mut ctx.dice, e, fx, a.a as Slot, a.b)
        }
        act::ACTIVATE_WITH_TARGET => {
            let fired = a.b & act::FIRED != 0;
            let target = (a.b & !act::FIRED) >> 8;
            if target < 0 || target >= crate::board::SLOTS as i16 || (a.b & 0xff) as usize >= PlayerAction::COUNT {
                return Flow::Unported;
            }
            activate_with_target(&mut ctx.pos, &mut ctx.dice, e, fx, a.a as Slot, PlayerAction::from_u8((a.b & 0xff) as u8), target, fired)
        }
        act::BLOCK => {
            // `client_block`: BLITZ with a target selection, else BLOCK; the defender, the five
            // block kinds (all false) and the alternate label of the Select sequence's jump
            // follow what the dispatch publishes.
            if a.a < 0 || a.a >= crate::board::SLOTS as i16 {
                return Flow::Unported;
            }
            let pos = &mut ctx.pos;
            // Without a target selection the block of a parked player: not ported.
            if pos.target.is_none() {
                return Flow::Unported;
            }
            e.p[DISPATCH] = dispatch_word(PlayerAction::Blitz);
            let flow = execute_step(pos, e, fx, NO_PLAYER, true);
            if flow == Flow::Unported {
                return flow;
            }
            fx.publish(ParamKey::BlockDefenderId, a.a as i32);
            fx.publish(ParamKey::UsingStab, 0);
            fx.publish(ParamKey::UsingChainsaw, 0);
            fx.publish(ParamKey::UsingVomit, 0);
            fx.publish(ParamKey::UsingBreatheFire, 0);
            fx.publish(ParamKey::UsingChomp, 0);
            fx.publish(ParamKey::UseAlternateLabel, 1);
            flow
        }
        act::MOVE | act::BLITZ_MOVE if !a.path.is_empty() => {
            // `Action::Move { path }` / `Action::BlitzMove { path }`: dispatch MOVE or
            // BLITZ_MOVE, publish the trimmed path and its start.
            let pos = &mut ctx.pos;
            let from = if pos.acting.slot == NO_SLOT { crate::geom::Coord::NONE } else { pos.board.coord(pos.acting.slot) };
            e.p[DISPATCH] = dispatch_word(if a.kind == act::MOVE { PlayerAction::Move } else { PlayerAction::BlitzMove });
            let path = match trim_unsafe_move_stack(pos, from, &a.path, pos.acting.flag(ap::JUMPING)) {
                Ok(p) => p,
                Err(Unported(_)) => return Flow::Unported,
            };
            let flow = execute_step(pos, e, fx, NO_PLAYER, false);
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
        act::DECLARE_JUMP => {
            // The client's CLIENT_ACTING_PLAYER for the player already acting, same action,
            // jumping: held for a parked MOVE.
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            if slot == NO_SLOT || pos.acting.action != Some(PlayerAction::Move) {
                return Flow::Unported;
            }
            let selectable = pos.is_active_team(slot)
                && pos.board.state(slot).is_some_and(|ps| ps.is_active())
                && !interrupted_by_dump_off(pos, slot);
            if !selectable || !limits::allows(pos, slot, Some(PlayerAction::Move)) {
                return Flow::Unported;
            }
            match declared_move(pos, &mut ctx.dice, e, slot, true) {
                Ok(()) => Flow::Continue,
                Err(Unported(_)) => Flow::Unported,
            }
        }
        // CLIENT_SYNCHRONOUS_MULTI_BLOCK (`Action::MultiBlock`): with an acting player the action
        // becomes MULTIPLE_BLOCK and is dispatched, and the targets (the `multi_block` pair) are
        // published after the dispatch; without one, `execute_step` alone.
        act::MULTI_BLOCK => {
            if !crate::steps::multi_block::pair_valid(a.a as i32) {
                return Flow::Unported;
            }
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            if slot == NO_SLOT {
                return execute_step(pos, e, fx, NO_PLAYER, false);
            }
            crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::MultipleBlock, false);
            e.p[DISPATCH] = dispatch_word(PlayerAction::MultipleBlock);
            let flow = execute_step(pos, e, fx, NO_PLAYER, false);
            if flow == Flow::Unported {
                return flow;
            }
            fx.publish(ParamKey::BlockTargets, a.a as i32);
            flow
        }
        // CLIENT_PASS (`Action::Pass { coord }`, bb2025 shared StepInitSelecting :256-277 with
        // TURN_ACTION_LIMIT and PASS_RANGE_GUARD): the throw of the acting player (a PASS_MOVE
        // player who parked, the pass after Treacherous). The pass action (a Hail Mary pass or
        // bomb, or a bomb, keeps its own) must be allowed, else the step keeps waiting; the
        // action becomes PASS, it is dispatched straight to the end of the step, and the square
        // is published when it is in range. Without an acting player, `execute_step`.
        act::PASS => {
            let pos = &mut ctx.pos;
            let slot = pos.acting.slot;
            if slot == NO_SLOT {
                return execute_step(pos, e, fx, NO_PLAYER, false);
            }
            let target = Coord::unpack(a.a);
            let pass_action = match pos.acting.action {
                Some(pa @ (PlayerAction::HailMaryPass | PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb)) => pa,
                _ => PlayerAction::Pass,
            };
            if !limits::allows(pos, slot, Some(pass_action)) {
                return Flow::Continue;
            }
            if pass_action == PlayerAction::Pass {
                crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::Pass, false);
            }
            fx.publish(ParamKey::DispatchPlayerAction, pass_action as i32);
            // `PassRangeService::ignores_client_pass` (after the change: the action read is the
            // dispatched one): a Hail Mary is in range with any square, any other throw needs the
            // thrower's square and a passing distance.
            let from = pos.board.coord(slot);
            let in_range = matches!(pass_action, PlayerAction::HailMaryPass | PlayerAction::HailMaryBomb)
                || crate::passing::pass_distance(pos, from, target).is_some();
            if in_range {
                fx.publish(ParamKey::TargetCoordinate, target.pack() as i32);
            }
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
        }
        act::END_TURN => {
            if rage_player(&ctx.pos) {
                return Flow::Unported;
            }
            e.p[END_TURN] = 1;
            execute_step(&mut ctx.pos, e, fx, NO_PLAYER, false)
        }
        act::END_PLAYER_ACTION => {
            if rage_player(&ctx.pos) {
                return Flow::Unported;
            }
            deselect(&mut ctx.pos, e, fx)
        }
        // CLIENT_USE_FUMBLEROOSKIE: the ball of a moving player starts to move; the command is
        // not handled, the step keeps waiting for the path.
        act::USE_SKILL if a.a != 0 && a.b == crate::enums::SkillId::Fumblerooskie as i16 => {
            crate::steps::init_moving::fumblerooskie(&mut ctx.pos, &mut ctx.dice);
            Flow::Continue
        }
        // CLIENT_USE_SKILL with `canIgnoreJumpModifiers` (Bounding Leap; no skill of the special
        // dispatch chain before it has the property): the acting player jumps without
        // modifiers, the jump squares are worked out, EXECUTE_STEP.
        act::USE_SKILL
            if a.a != 0
                && (0..crate::enums::SkillId::COUNT as i16).contains(&a.b)
                && crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::CAN_IGNORE_JUMP_MODIFIERS) =>
        {
            // `setJumpsWithoutModifiers(true)` also sets `jumping` when the flag changes.
            if !ctx.pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS) {
                ctx.pos.acting.set_flag(ap::JUMPS_WITHOUT_MODIFIERS, true);
                ctx.pos.acting.set_flag(ap::JUMPING, true);
            }
            if crate::moves::update_move_squares(&mut ctx.pos, true).is_err() {
                return Flow::Unported;
            }
            execute_step(&mut ctx.pos, e, fx, NO_PLAYER, false)
        }
        _ => Flow::Unported,
    }
}

/// (m37 r14) Whether `deselect`'s confirmation dialog is up: a committed target selection of a
/// blitz that has neither blocked nor moved (the dialog `deselect` waits on; a command that
/// changes any of these closes it).
pub(crate) fn confirm_open(pos: &Position) -> bool {
    let Some(t) = pos.target else { return false };
    let only_standing_up = pos.acting.flag(ap::STANDING_UP) && pos.acting.current_move == 3;
    let unmoved = pos.acting.current_move == 0 || only_standing_up;
    t.committed && pos.acting.action.is_some_and(is_blitzing) && !pos.acting.flag(ap::HAS_BLOCKED) && unmoved
}

/// `deselect`: the acting player's action is given up. A blitz whose target is chosen but which
/// has neither blocked nor moved is handed back (the blitz is unused again, the player gets the
/// state from before the activation and has not moved), unless the selection is committed: then
/// the coach is asked to confirm and the step waits. An unmoved player loses the Incorporeal
/// enhancement. A carried partner and a gaze with a target selection are unported.
fn deselect(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = pos.acting.slot;
    // `skip_inactive_selection`
    if slot == NO_SLOT {
        return Flow::Continue;
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_CARRY_PARTNER) {
        debug_assert!(false, "I'll Carry You is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // `has_active_enhancement(canAvoidDodging)`: the one such enhancement the fast core holds is
    // Incorporeal's tracked grant (another active one: refused).
    let avoid_dodge = pos.players.grant() == Some(crate::players::Grant { slot, skill: SkillId::Incorporeal });
    if !avoid_dodge && p.has_prop(prop::CAN_AVOID_DODGING) && reroll::only_skill_with(pos, slot, prop::CAN_AVOID_DODGING) != Some(Some(SkillId::Incorporeal)) {
        // (m37 r16, class a) In bb2025 only Incorporeal has canAvoidDodging (skill_id.rs).
        debug_assert!(false, "InitSelecting: a canAvoidDodging skill other than Incorporeal");
        return Flow::Unported;
    }
    // `has_only_standing_up_move`
    let only_standing_up = pos.acting.flag(ap::STANDING_UP) && pos.acting.current_move == 3;
    let unmoved = pos.acting.current_move == 0 || only_standing_up;
    if let Some(t) = pos.target {
        let action = pos.acting.action;
        // `unused_gaze` needs the gaze skill's use.
        if matches!(action, Some(PlayerAction::Gaze) | Some(PlayerAction::GazeMove) | Some(PlayerAction::GazeSelect)) {
            return Flow::Unported;
        }
        let unused_blitz = action.is_some_and(is_blitzing) && !pos.acting.flag(ap::HAS_BLOCKED);
        if unused_blitz && unmoved {
            if t.committed {
                // The confirmation dialog.
                return Flow::Continue;
            }
            pos.set_blitz_used(false);
            if let Some(old) = t.old_state {
                // (A Squig Rage player does not come here: `command` turns him away.)
                pos.board.set_state(slot, if only_standing_up { old.change_base(PRONE) } else { old });
            }
            pos.acting.set_flag(ap::HAS_MOVED, false);
            pos.acting.current_move = 0;
            pos.acting.set_flag(ap::STANDING_UP, false);
        }
    }
    // `remove_avoid_dodging` of an unmoved player (both branches): the enhancement goes and
    // Incorporeal is unused again.
    if avoid_dodge && unmoved {
        if !pos.players.ungrant() {
            // (m37 r17, class a) Every table with a grant knows the table without it
            // (`players::derive`: a raise after the grant derives the base with the same raise,
            // or is refused; the bridge's `TableX::build_granted`), as end_feeding.rs asserts.
            debug_assert!(false, "InitSelecting: a tracked grant whose table does not know its base");
            return Flow::Unported;
        }
        pos.acting.used_skills.remove(SkillId::Incorporeal);
        if reroll::tracked(SkillId::Incorporeal) {
            pos.used[slot as usize].remove(SkillId::Incorporeal);
        }
    }
    pos.g.stalling = false;
    e.p[END_PLAYER_ACTION] = 1;
    execute_step(pos, e, fx, NO_PLAYER, false)
}

/// The `Action::ActivatePlayer` arm for `PlayerActionChoice::Block` with its folded defender
/// (`NO_PLAYER` for none): the action is dispatched at once (`forceGotoOnDispatch`), the
/// defender rides to EndSelecting as BLOCK_DEFENDER_ID, and with a defender the Select
/// sequence's jump is told to skip the stand-up (USE_ALTERNATE_LABEL).
fn activate_block<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx, slot: Slot, defender: i16) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    if !selectable || !limits::allows(pos, slot, Some(PlayerAction::Block)) {
        return Flow::Continue;
    }
    declare_pass_state(pos, slot, PlayerAction::Block);
    crate::select::change_player_action_held(pos, dice, slot, PlayerAction::Block, false);
    e.p[FORCE_GOTO] = 1;
    e.p[DISPATCH] = dispatch_word(PlayerAction::Block);
    if defender == NO_PLAYER {
        pos.acting.set_flag(ap::STANDING_UP, false);
    }
    if apply_moving_activation_updates(pos, slot, PlayerAction::Block).is_err() || check_for_staller_rec(pos, dice).is_err() {
        return Flow::Unported;
    }
    let flow = execute_step(pos, e, fx, defender, false);
    if flow != Flow::Unported && defender != NO_PLAYER {
        fx.publish(ParamKey::UseAlternateLabel, 1);
    }
    flow
}

/// The `Action::ActivatePlayer` arm for a declared block alternative (`special_block`: held for
/// STAB and PROJECTILE_VOMIT) with its folded defender: the acting action is the declared one, BLOCK is dispatched
/// at once (`forceGotoOnDispatch`), then the stand-up movement, the move squares and the
/// stalling check; `execute_step` publishes the dispatch, the defender and the block kind the
/// acting action names, and the Select sequence's jump is told to skip the stand-up
/// (USE_ALTERNATE_LABEL). (The selectable gate and the once-per-turn limit ran in the caller.)
fn activate_special_block<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx, slot: Slot, declared: PlayerAction, defender: i16) -> Flow {
    declare_pass_state(pos, slot, declared);
    crate::select::change_player_action_held(pos, dice, slot, declared, false);
    e.p[FORCE_GOTO] = 1;
    e.p[DISPATCH] = dispatch_word(PlayerAction::Block);
    if apply_moving_activation_updates(pos, slot, declared).is_err() || check_for_staller_rec(pos, dice).is_err() {
        return Flow::Unported;
    }
    let flow = execute_step(pos, e, fx, defender, false);
    if flow != Flow::Unported && defender != NO_PLAYER {
        fx.publish(ParamKey::UseAlternateLabel, 1);
    }
    flow
}

/// The declared block alternatives `act::ACTIVATE` and `act::ACTIVATE_WITH_TARGET` carry (of the
/// engine's `special_block` list): STAB, PROJECTILE_VOMIT, BREATHE_FIRE, CHAINSAW, CHOMP and
/// THE_FLASHING_BLADE (12-25; its block is a stab, `block_kind_of`).
fn is_special_block(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Stab
            | PlayerAction::ProjectileVomit
            | PlayerAction::BreatheFire
            | PlayerAction::Chainsaw
            | PlayerAction::Chomp
            | PlayerAction::TheFlashingBlade
            // KICK_EM_BLOCK (its block carries USING_CHAINSAW, `block_kind_of`) and VICIOUS_VINES
            // (a plain block on a target two squares away), 12-26.
            | PlayerAction::KickEmBlock
            | PlayerAction::ViciousVines
    )
}

/// The block kind (`ParamKey::UsingStab` and the others) a declared block alternative carries
/// into the Block or BlitzBlock sequence (`target_params` of `execute_step`).
fn block_kind_of(action: Option<PlayerAction>) -> Option<ParamKey> {
    match action? {
        PlayerAction::Stab | PlayerAction::TheFlashingBlade => Some(ParamKey::UsingStab),
        PlayerAction::Chainsaw | PlayerAction::KickEmBlock => Some(ParamKey::UsingChainsaw),
        PlayerAction::ProjectileVomit => Some(ParamKey::UsingVomit),
        PlayerAction::BreatheFire => Some(ParamKey::UsingBreatheFire),
        PlayerAction::Chomp => Some(ParamKey::UsingChomp),
        _ => None,
    }
}

/// The `Action::ActivatePlayer` arm for a choice that declares `declared` and nothing else.
fn activate<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx, slot: Slot, declared: PlayerAction) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    // `skip_inactive_selection`: nothing changes, the step waits again.
    if !selectable || !limits::allows(pos, slot, Some(declared)) {
        return Flow::Continue;
    }
    // MULTIPLE_BLOCK is two-phase: the declaration only sets the acting player; the step waits
    // for the targets (`act::MULTI_BLOCK`).
    if declared == PlayerAction::MultipleBlock {
        pos.g.original_bombardier = NO_SLOT;
        crate::select::change_player_action_held(pos, dice, slot, PlayerAction::MultipleBlock, false);
        if check_for_staller_rec(pos, dice).is_err() {
            return Flow::Unported;
        }
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    // WISDOM_OF_THE_WHITE_DWARF, RAIDING_PARTY, AUTO_GAZE_ZOAT and BALEFUL_HEX (the client's MOVE
    // declaration and its skill command): the bombardier reset, the action MOVE, the skill's
    // action dispatched at once (`forceGotoOnDispatch`), the stalling check.
    if matches!(
        declared,
        PlayerAction::WisdomOfTheWhiteDwarf
            | PlayerAction::RaidingParty
            | PlayerAction::AutoGazeZoat
            | PlayerAction::BlackInk
            | PlayerAction::BalefulHex
            | PlayerAction::CatchOfTheDay
            | PlayerAction::LookIntoMyEyes
            | PlayerAction::ThenIStartedBlastin
    ) {
        pos.g.original_bombardier = NO_SLOT;
        crate::select::change_player_action_held(pos, dice, slot, PlayerAction::Move, false);
        e.p[DISPATCH] = dispatch_word(declared);
        e.p[FORCE_GOTO] = 1;
        if check_for_staller_rec(pos, dice).is_err() {
            return Flow::Unported;
        }
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    // TREACHEROUS: the same with the action PASS_MOVE (the client's CLIENT_ACTING_PLAYER(PASS_MOVE)).
    if declared == PlayerAction::Treacherous {
        pos.g.original_bombardier = NO_SLOT;
        crate::select::change_player_action_held(pos, dice, slot, PlayerAction::PassMove, false);
        e.p[DISPATCH] = dispatch_word(declared);
        e.p[FORCE_GOTO] = 1;
        if check_for_staller_rec(pos, dice).is_err() {
            return Flow::Unported;
        }
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    if declared == PlayerAction::Blitz {
        // With a target selection the declaration takes the engine's other arms.
        if pos.target.is_some() {
            return Flow::Unported;
        }
        return match declare_blitz(pos, dice, e, slot) {
            Ok(()) => execute_step(pos, e, fx, NO_PLAYER, false),
            Err(Unported(_)) => Flow::Unported,
        };
    }
    // PASS_MOVE and HAND_OVER_MOVE take the same general tail: the action is its own dispatch
    // (not forced), and the receiver folded into the declaration is read by nothing (the
    // engine's `execute_step` gives a target to the dispatches PASS and HAND_OVER only).
    // PUNT takes the same general tail too: it dispatches itself, and a folded target is read
    // by nothing.
    // SECURE_THE_BALL too (the general arm: it is its own dispatch, no target is published).
    if targetless_throw(declared)
        || matches!(declared, PlayerAction::PassMove | PlayerAction::HandOverMove | PlayerAction::Punt | PlayerAction::SecureTheBall)
        // FURIOUS_OUTBURST (12-26): the general tail; it dispatches itself, a folded target is
        // read by nothing.
        || declared == PlayerAction::FuriousOutburst
    {
        // A target selection left by another activation: not looked into here.
        if pos.target.is_some() {
            return Flow::Unported;
        }
        return match declare_targetless(pos, dice, e, slot, declared) {
            Ok(()) => execute_step(pos, e, fx, NO_PLAYER, false),
            Err(Unported(_)) => Flow::Unported,
        };
    }
    // STAND_UP, STAND_UP_BLITZ and KICK_EM_BLITZ (12-27): the general tail. Each is its own
    // dispatch; KICK_EM_BLITZ is `forceDispatch` (`force_goto_on_dispatch`); no target is read.
    if matches!(declared, PlayerAction::StandUp | PlayerAction::StandUpBlitz | PlayerAction::KickEmBlitz) {
        if pos.target.is_some() {
            return Flow::Unported;
        }
        if declare_targetless(pos, dice, e, slot, declared).is_err() {
            return Flow::Unported;
        }
        e.p[FORCE_GOTO] = (declared == PlayerAction::KickEmBlitz) as i16;
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    if declared == PlayerAction::Gaze {
        // A gaze declared without a victim (the agents found nobody to gaze at): the
        // declaration GAZE_MOVE with its stalling check, then the deselect, which resets the
        // stalling mark and ends the action.
        if pos.target.is_some() {
            return Flow::Unported;
        }
        declare_pass_state(pos, slot, PlayerAction::Gaze);
        crate::select::change_player_action_held(pos, dice, slot, PlayerAction::GazeMove, false);
        if check_for_staller_rec(pos, dice).is_err() {
            return Flow::Unported;
        }
        pos.g.stalling = false;
        e.p[END_PLAYER_ACTION] = 1;
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    // THROW_KEG without a target: the pass state reset, then the action ends before any
    // declaration (no action change, no stalling check).
    if declared == PlayerAction::ThrowKeg {
        if pos.target.is_some() {
            return Flow::Unported;
        }
        declare_pass_state(pos, slot, declared);
        e.p[END_PLAYER_ACTION] = 1;
        return execute_step(pos, e, fx, NO_PLAYER, false);
    }
    // A block alternative declared without a defender: the special block's arm with none.
    if is_special_block(declared) {
        return activate_special_block(pos, dice, e, fx, slot, declared, NO_PLAYER);
    }
    if declared != PlayerAction::Move {
        return Flow::Unported;
    }
    match plain_move(pos, dice, e, slot) {
        Ok(()) => Flow::Continue,
        Err(Unported(_)) => Flow::Unported,
    }
}

/// The `Action::ActivatePlayer` arm for a THROW_TEAM_MATE declared with the team-mate to throw
/// (the folded target): the declaration of the targetless throw, then the dispatch with the
/// thrown player. Every other declared action is unported.
fn activate_with_target<D: Dice>(
    pos: &mut Position,
    dice: &mut D,
    e: &mut Entry,
    fx: &mut Fx,
    slot: Slot,
    declared: PlayerAction,
    target: i16,
    fired: bool,
) -> Flow {
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    if !selectable || !limits::allows(pos, slot, Some(declared)) {
        return Flow::Continue;
    }
    if fired {
        // The fired MOVE form: the declaration of the MOVE form (`fired_declaration`), then the
        // PASS or HAND_OVER as declared with its receiver.
        let first = match declared {
            PlayerAction::Pass => PlayerAction::PassMove,
            PlayerAction::HandOver => PlayerAction::HandOverMove,
            _ => return Flow::Unported,
        };
        crate::select::change_player_action_held(pos, dice, slot, first, false);
    }
    if declared == PlayerAction::Foul {
        return match declare_foul(pos, dice, e, slot) {
            Ok(()) => execute_step(pos, e, fx, target, false),
            Err(Unported(_)) => Flow::Unported,
        };
    }
    if is_special_block(declared) {
        if fired {
            return Flow::Unported;
        }
        return activate_special_block(pos, dice, e, fx, slot, declared, target);
    }
    if declared == PlayerAction::Gaze {
        if fired || pos.target.is_some() {
            return Flow::Unported;
        }
        return match declare_gaze(pos, dice, e, slot) {
            Ok(()) => execute_step(pos, e, fx, target, false),
            Err(Unported(_)) => Flow::Unported,
        };
    }
    if !matches!(
        declared,
        PlayerAction::ThrowTeamMate
            | PlayerAction::KickTeamMate
            | PlayerAction::Pass
            | PlayerAction::HandOver
            | PlayerAction::ThrowBomb
            | PlayerAction::HailMaryPass
            | PlayerAction::ThrowKeg
            | PlayerAction::AllYouCanEat
    ) {
        return Flow::Unported;
    }
    match declare_targetless(pos, dice, e, slot, declared) {
        Ok(()) => execute_step(pos, e, fx, target, false),
        Err(Unported(_)) => Flow::Unported,
    }
}

/// The `Action::ActivatePlayer` arm for the declarations the engine follows with a skill command
/// (`act::ACTIVATE_SKILL_MOVE`): Incorporeal (the MOVE declaration, then the `canAvoidDodging`
/// arm of CLIENT_USE_SKILL; the move parks), Shot to Nothing (the PASS_MOVE declaration, its
/// stalling check, then the `canGainHailMary` arm) and the fired Shot to Nothing (PASS_MOVE and
/// PASS with the receiver, then the skill). A target selection is not looked into here.
fn activate_skill_move<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, fx: &mut Fx, slot: Slot, b: i16) -> Flow {
    let kind = b & 0xff;
    let declared = match kind {
        act::SKILL_MOVE_INCORPOREAL => PlayerAction::Move,
        act::SKILL_MOVE_SHOT_TO_NOTHING => PlayerAction::PassMove,
        act::SKILL_MOVE_SHOT_TO_NOTHING_FIRED => PlayerAction::Pass,
        _ => return Flow::Unported,
    };
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !interrupted_by_dump_off(pos, slot);
    if !selectable || !limits::allows(pos, slot, Some(declared)) {
        return Flow::Continue;
    }
    if pos.target.is_some() {
        return Flow::Unported;
    }
    match kind {
        act::SKILL_MOVE_INCORPOREAL => {
            declare_pass_state(pos, slot, PlayerAction::Move);
            // The move squares of this change and of the skill are written again by the moving
            // updates below; the stalling check in between reads no move square.
            // (m37, class a) Refuses nothing (`select::change_player_action_held`).
            let changed = change_player_action_before_moving_updates(pos, dice, slot, PlayerAction::Move, false);
            debug_assert!(changed.is_ok(), "change_player_action refused");
            e.p[FORCE_GOTO] = 0;
            e.p[DISPATCH] = NO_ACTION;
            if avoid_dodging(pos, dice, slot).is_err()
                || check_for_staller_rec(pos, dice).is_err()
                || apply_moving_activation_updates(pos, slot, PlayerAction::Move).is_err()
            {
                return Flow::Unported;
            }
            Flow::Continue
        }
        act::SKILL_MOVE_SHOT_TO_NOTHING => {
            if declare_targetless(pos, dice, e, slot, PlayerAction::PassMove).is_err() || gain_hail_mary(pos, dice, slot).is_err() {
                return Flow::Unported;
            }
            execute_step(pos, e, fx, NO_PLAYER, false)
        }
        _ => {
            let target = b >> 8;
            if !(0..crate::board::SLOTS as i16).contains(&target) {
                return Flow::Unported;
            }
            crate::select::change_player_action_held(pos, dice, slot, PlayerAction::PassMove, false);
            if declare_targetless(pos, dice, e, slot, PlayerAction::Pass).is_err()
                || gain_hail_mary(pos, dice, slot).is_err()
            {
                return Flow::Unported;
            }
            execute_step(pos, e, fx, target, false)
        }
    }
}

/// The tracked skill enhancement of `skill` for the slot's player (`add_skill_enhancement`),
/// when he does not hold it yet. `Err`: the position cannot hold it (another grant, or a table
/// without it).
fn grant_enhancement(pos: &mut Position, slot: Slot, skill: SkillId) -> Result<(), Unported> {
    let g = crate::players::Grant { slot, skill };
    if pos.players.grant() == Some(g) {
        return Ok(());
    }
    let mut players = pos.players;
    if !players.grant_tracked(slot) || players.grant() != Some(g) {
        // (m37 r18, class a) A Wisdom grant is held next to the tracked one (players.rs grant
        // list); no other tracked grant is held (each is the acting player's and goes when he
        // stops acting: special_effect.rs `zap_player`); the player holds this one tracked skill
        // (one star special rule each); every table makes the grant (`players::derive`).
        debug_assert!(false, "InitSelecting: a tracked grant the table cannot make");
        return Err(Unported("a tracked skill enhancement the table does not hold"));
    }
    pos.players = players;
    Ok(())
}

/// StepInitSelecting's CLIENT_USE_SKILL `canAvoidDodging` arm (`apply_avoid_dodging`): the
/// player's unused skill with the property (Incorporeal) gives its enhancement
/// (`ignoreTacklezonesWhenMoving`) unless he holds it, and is marked used. Without such a skill,
/// nothing. `Err`: another skill of the property, or an enhancement the position cannot hold.
fn avoid_dodging<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> Result<(), Unported> {
    if !reroll::has_unused_skill_with(pos, slot, prop::CAN_AVOID_DODGING) {
        return Ok(());
    }
    if reroll::only_skill_with(pos, slot, prop::CAN_AVOID_DODGING) != Some(Some(SkillId::Incorporeal)) {
        // (m37 r16, class a) In bb2025 only Incorporeal has canAvoidDodging.
        debug_assert!(false, "InitSelecting: a canAvoidDodging skill other than Incorporeal");
        return Err(Unported("a canAvoidDodging skill other than Incorporeal"));
    }
    grant_enhancement(pos, slot, SkillId::Incorporeal)?;
    reroll::mark_skill_used(pos, slot, SkillId::Incorporeal);
    // `ReportSkillUse(acting, skill, true, AVOID_DODGING)`.
    if D::RECORDS {
        use crate::report::{su, Rep};
        dice.report(Rep::SkillUse { slot, skill: SkillId::Incorporeal, used: true, use_: su::AVOID_DODGING, null_skill: false });
    }
    Ok(())
}

/// StepInitSelecting's CLIENT_USE_SKILL `canGainHailMary` arm (`use_gain_hail_mary_skill`): the
/// acting player's unused skill with the property (Shot to Nothing) gives its enhancement (Hail
/// Mary Pass); it is not marked used. Without such a skill, nothing. `Err`: another skill of the
/// property, or an enhancement the position cannot hold.
fn gain_hail_mary<D: Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> Result<(), Unported> {
    if !reroll::has_unused_skill_with(pos, slot, prop::CAN_GAIN_HAIL_MARY) {
        return Ok(());
    }
    if reroll::only_skill_with(pos, slot, prop::CAN_GAIN_HAIL_MARY) != Some(Some(SkillId::ShotToNothing)) {
        // (m37 r16, class a) In bb2025 only Shot to Nothing has canGainHailMary.
        debug_assert!(false, "InitSelecting: a canGainHailMary skill other than Shot to Nothing");
        return Err(Unported("a canGainHailMary skill other than Shot to Nothing"));
    }
    grant_enhancement(pos, slot, SkillId::ShotToNothing)?;
    // `ReportSkillUse(acting, skill, true, GAIN_HAIL_MARY)`.
    if D::RECORDS {
        use crate::report::{su, Rep};
        dice.report(Rep::SkillUse { slot, skill: SkillId::ShotToNothing, used: true, use_: su::GAIN_HAIL_MARY, null_skill: false });
    }
    Ok(())
}

/// A FOUL declared with the player to foul: the engine replays the client's two commands, the
/// declaration (FOUL_MOVE) and the foul (FOUL); the dispatch is FOUL (not forced), then the
/// stand-up movement, the move squares and the stalling check.
fn declare_foul<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    declare_pass_state(pos, slot, PlayerAction::Foul);
    change_player_action(pos, dice, slot, PlayerAction::FoulMove, false)?;
    change_player_action(pos, dice, slot, PlayerAction::Foul, false)?;
    e.p[FORCE_GOTO] = 0;
    e.p[DISPATCH] = dispatch_word(PlayerAction::Foul);
    apply_moving_activation_updates(pos, slot, PlayerAction::Foul)?;
    check_for_staller_rec(pos, dice)
}

/// A GAZE declared with its victim: the engine replays the client's two commands, the
/// declaration (GAZE_MOVE) and CLIENT_GAZE (GAZE); the dispatch is GAZE (not forced), then the
/// stand-up movement, the move squares and the stalling check.
fn declare_gaze<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    declare_pass_state(pos, slot, PlayerAction::Gaze);
    change_player_action(pos, dice, slot, PlayerAction::GazeMove, false)?;
    change_player_action(pos, dice, slot, PlayerAction::Gaze, false)?;
    e.p[FORCE_GOTO] = 0;
    e.p[DISPATCH] = dispatch_word(PlayerAction::Gaze);
    apply_moving_activation_updates(pos, slot, PlayerAction::Gaze)?;
    check_for_staller_rec(pos, dice)
}

/// The declarations `act::ACTIVATE` carries besides MOVE and BLITZ: PASS, HAND_OVER,
/// THROW_TEAM_MATE and KICK_TEAM_MATE, each without its folded target.
fn targetless_throw(a: PlayerAction) -> bool {
    matches!(
        a,
        PlayerAction::Pass
            | PlayerAction::HandOver
            | PlayerAction::ThrowTeamMate
            | PlayerAction::KickTeamMate
            | PlayerAction::ThrowBomb
            | PlayerAction::HailMaryPass
    )
}

/// A PASS, HAND_OVER, THROW_TEAM_MATE or KICK_TEAM_MATE declared without a target (the general
/// tail of the `Action::ActivatePlayer` arm): the action changes, it is the dispatch (not
/// forced), a team-mate thrower does not stand up, then the stand-up movement, the move squares
/// and the stalling check. `execute_step` then gives the action up (no target).
fn declare_targetless<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot, declared: PlayerAction) -> Result<(), Unported> {
    declare_pass_state(pos, slot, declared);
    change_player_action(pos, dice, slot, declared, false)?;
    e.p[FORCE_GOTO] = 0;
    // ALL_YOU_CAN_EAT dispatches its delegate, THROW_BOMB.
    e.p[DISPATCH] = dispatch_word(crate::acting::delegate(declared));
    if matches!(declared, PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate) {
        pos.acting.set_flag(ap::STANDING_UP, false);
    }
    apply_moving_activation_updates(pos, slot, declared)?;
    check_for_staller_rec(pos, dice)
}

/// A BLITZ declared without a target selection: the action is BLITZ_MOVE, BLITZ_SELECT is
/// dispatched at once (`forceGotoOnDispatch`), then the stand-up movement, the move squares and
/// the stalling check.
fn declare_blitz<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    // The engine's blitz arm resets the bombardier alone (the two-bomb flag stays).
    pos.g.original_bombardier = NO_SLOT;
    // The move squares of this change are written again by the moving updates below.
    change_player_action_before_moving_updates(pos, dice, slot, PlayerAction::BlitzMove, false)?;
    e.p[DISPATCH] = dispatch_word(PlayerAction::BlitzSelect);
    e.p[FORCE_GOTO] = 1;
    apply_moving_activation_updates(pos, slot, PlayerAction::BlitzMove)?;
    check_for_staller_rec(pos, dice)
}

/// A plain MOVE declaration parks: no dispatch, the stalling check, the stand-up movement and
/// the move squares; the step then waits for the path or the deselect.
pub(crate) fn plain_move<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot) -> Result<(), Unported> {
    declared_move(pos, dice, e, slot, false)
}

/// [`plain_move`], `jumping` as declared (`declare_player(.., jumping)`: a jump declared at a
/// parked MOVE parks again with the jump squares).
fn declared_move<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry, slot: Slot, jumping: bool) -> Result<(), Unported> {
    declare_pass_state(pos, slot, PlayerAction::Move);
    // The move squares of this change are written again by the moving updates below; the
    // stalling check in between reads no move square and leaves the acting player's slot.
    change_player_action_before_moving_updates(pos, dice, slot, PlayerAction::Move, jumping)?;
    e.p[FORCE_GOTO] = 0;
    e.p[DISPATCH] = NO_ACTION;
    check_for_staller_rec(pos, dice)?;
    apply_moving_activation_updates(pos, slot, PlayerAction::Move)
}

/// `legal_move_targets(game, player).is_empty()`: no free square next to the player, or the
/// move and both rushes are spent.
fn no_step(pos: &Position, slot: Slot) -> Result<bool, Unported> {
    let start = pos.board.coord(slot);
    if start.is_none() {
        return Ok(true);
    }
    let ma = pos.ma(slot) as i16;
    if pos.acting.current_move >= ma + 2 {
        return Ok(true);
    }
    if pos.acting.flag(ap::JUMPING) {
        // `jump_move_targets`: a free pitch square two steps away that is a valid jump.
        for dx in -2i8..=2 {
            for dy in -2i8..=2 {
                let c = start.add(dx, dy);
                if c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT && crate::moves::is_valid_jump(pos, slot, start, c) {
                    return Ok(false);
                }
            }
        }
        return Ok(true);
    }
    Ok(!start.neighbours().iter().any(|n| n.is_on_pitch() && pos.board.player_at(*n) == NO_SLOT))
}

/// `execute_step`. `target`: the folded target of the command that runs it (`folded_target`),
/// `NO_PLAYER` for none. `block_by_command`: the command is `Action::Block`.
fn execute_step(pos: &mut Position, e: &mut Entry, fx: &mut Fx, target: i16, block_by_command: bool) -> Flow {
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
        // A ball or team-mate throw without a target is given up: the deselect, which also
        // resets the stalling mark. (`thrown_by_command` belongs to a command that is not
        // mapped.) With a target the action's sequence is not ported.
        if [
            PlayerAction::HandOver,
            PlayerAction::Pass,
            PlayerAction::ThrowTeamMate,
            PlayerAction::KickTeamMate,
            PlayerAction::ThrowBomb,
            PlayerAction::HailMaryPass,
        ]
        .iter()
            .any(|a| e.p[DISPATCH] == dispatch_word(*a))
        {
            if target == NO_PLAYER {
                pos.g.stalling = false;
                fx.publish(ParamKey::EndPlayerAction, 1);
                return Flow::Goto(label);
            }
            // With the team-mate to throw: the dispatch and the thrown player, for
            // EndSelecting (a kick also IS_KICKED_PLAYER). With the receiver of a pass or a
            // hand-over, or the player a bomb is thrown at: the dispatch and his square.
            for a in [PlayerAction::Pass, PlayerAction::HandOver, PlayerAction::ThrowBomb, PlayerAction::HailMaryPass] {
                if e.p[DISPATCH] == dispatch_word(a) {
                    let at = if (target as usize) < crate::board::SLOTS { pos.board.coord(target as Slot) } else { Coord::NONE };
                    if !at.is_on_pitch() {
                        // The engine publishes the dispatch alone for a receiver without a
                        // square, and InitPassing then waits.
                        return Flow::Unported;
                    }
                    fx.publish(ParamKey::DispatchPlayerAction, a as i32);
                    fx.publish(ParamKey::TargetCoordinate, at.pack() as i32);
                    return if pos.acting.flag(ap::STANDING_UP) { Flow::Next } else { Flow::Goto(label) };
                }
            }
            let kicked = e.p[DISPATCH] == dispatch_word(PlayerAction::KickTeamMate);
            if !kicked && e.p[DISPATCH] != dispatch_word(PlayerAction::ThrowTeamMate) {
                // (a) The six throws of the list: the four ball throws returned above, the
                // kick is `kicked`, what is left is the team-mate throw.
                debug_assert!(false, "a throw dispatch outside the list");
                return Flow::Unported;
            }
            let a = if kicked { PlayerAction::KickTeamMate } else { PlayerAction::ThrowTeamMate };
            fx.publish(ParamKey::DispatchPlayerAction, a as i32);
            fx.publish(ParamKey::ThrownPlayerId, target as i32);
            if kicked {
                fx.publish(ParamKey::IsKickedPlayer, 1);
            }
            return if pos.acting.flag(ap::STANDING_UP) { Flow::Next } else { Flow::Goto(label) };
        }
        let standing_up = pos.acting.flag(ap::STANDING_UP);
        if e.p[DISPATCH] == dispatch_word(PlayerAction::Foul) {
            // With the player to foul, for EndSelecting. (m37 r11) A foul dispatched without one
            // publishes the action alone: InitFouling then waits for `act::FOUL`.
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Foul as i32);
            if target != NO_PLAYER {
                fx.publish(ParamKey::FoulDefenderId, target as i32);
            }
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        if e.p[DISPATCH] == dispatch_word(PlayerAction::Block) {
            // With a defender: the defender, and the block kind a declared block alternative
            // names (CLIENT_BLOCK's flag). The block kind of a declared BLOCK is chosen at the
            // block in BB2025 (`client_block_alternative` is none).
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Block as i32);
            if target != NO_PLAYER {
                fx.publish(ParamKey::BlockDefenderId, target as i32);
                if let Some(k) = block_kind_of(pos.acting.action) {
                    fx.publish(k, 1);
                }
            }
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        if e.p[DISPATCH] == dispatch_word(PlayerAction::Blitz) {
            let folded = pos.folded_blitz_target;
            let defender = if folded != NO_SLOT { folded as i16 } else { target };
            // `folded_blitz_target.take()`
            pos.folded_blitz_target = NO_SLOT;
            // A blitz with nobody to block ends the turn.
            if defender == NO_PLAYER && !block_by_command {
                fx.publish(ParamKey::EndTurn, 1);
                fx.publish(ParamKey::CheckForgo, 1);
                return Flow::Goto(label);
            }
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32);
            if defender != NO_PLAYER {
                fx.publish(ParamKey::BlockDefenderId, defender as i32);
                // With a defender the block kind the acting action names is published too.
                if let Some(k) = block_kind_of(pos.acting.action) {
                    fx.publish(k, 1);
                }
            }
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        if e.p[DISPATCH] == dispatch_word(PlayerAction::BlitzSelect) {
            // The stand-up runs in the Select sequence of the second pass: always the label.
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::BlitzSelect as i32);
            return Flow::Goto(label);
        }
        if e.p[DISPATCH] == dispatch_word(PlayerAction::BlitzMove) {
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::BlitzMove as i32);
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        // The MOVE forms of the pass and the hand-over: the dispatch alone (EndSelecting opens
        // the Move sequence, where the player moves or throws).
        // And the punt: the dispatch alone (EndSelecting pushes the Punt sequence). And Secure
        // the Ball: the dispatch alone (EndSelecting pushes the Move sequence).
        // And Wisdom of the White Dwarf, Raiding Party and the Zoat's gaze: the dispatch alone
        // (EndSelecting pushes their sequences over the Select sequence).
        for a in [
            PlayerAction::PassMove,
            PlayerAction::HandOverMove,
            PlayerAction::Punt,
            PlayerAction::SecureTheBall,
            PlayerAction::WisdomOfTheWhiteDwarf,
            PlayerAction::RaidingParty,
            PlayerAction::AutoGazeZoat,
            PlayerAction::BlackInk,
            PlayerAction::BalefulHex,
            PlayerAction::CatchOfTheDay,
            PlayerAction::LookIntoMyEyes,
            PlayerAction::ThenIStartedBlastin,
            PlayerAction::Treacherous,
            PlayerAction::MultipleBlock,
            // FURIOUS_OUTBURST (12-26): EndSelecting pushes its sequence alone.
            PlayerAction::FuriousOutburst,
            // STAND_UP, STAND_UP_BLITZ and KICK_EM_BLITZ: the dispatch alone (EndSelecting
            // ends the stand-up, pushes the Select sequence for the stand-up blitz, the Move
            // sequence for the Kick 'em blitz).
            PlayerAction::StandUp,
            PlayerAction::StandUpBlitz,
            PlayerAction::KickEmBlitz,
        ] {
            if e.p[DISPATCH] == dispatch_word(a) {
                fx.publish(ParamKey::DispatchPlayerAction, a as i32);
                return if standing_up { Flow::Next } else { Flow::Goto(label) };
            }
        }
        // A keg with its target (CLIENT_THROW_KEG's TARGET_PLAYER_ID), for EndSelecting. (A
        // keg declared without one is given up at the declaration.)
        if e.p[DISPATCH] == dispatch_word(PlayerAction::ThrowKeg) {
            if target == NO_PLAYER {
                // (a) A keg declared without a target is given up at the declaration.
                debug_assert!(false, "a keg dispatched without its target");
                return Flow::Unported;
            }
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::ThrowKeg as i32);
            fx.publish(ParamKey::TargetPlayerId, target as i32);
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        // A gaze with its victim (CLIENT_GAZE's GAZE_VICTIM_ID), for EndSelecting. (A gaze
        // declared without one is given up at the declaration.)
        if e.p[DISPATCH] == dispatch_word(PlayerAction::Gaze) {
            if target == NO_PLAYER {
                // (a) A gaze declared without a victim is given up at the declaration.
                debug_assert!(false, "a gaze dispatched without its victim");
                return Flow::Unported;
            }
            fx.publish(ParamKey::DispatchPlayerAction, PlayerAction::Gaze as i32);
            fx.publish(ParamKey::GazeVictimId, target as i32);
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        if e.p[DISPATCH] != dispatch_word(PlayerAction::Move) {
            // (m37 r10) The engine's tail for the other dispatches (step_init_selecting.rs
            // :1907-1921): REMOVE_CONFUSION goes on to the next step with no dispatch (Java
            // sets none for it); any other action publishes its dispatch alone (its target
            // parameters are those of the arms above), the next step for a player standing up
            // (not BLITZ_SELECT), else the label. The step sets none of them itself: they come
            // with an engine step loaded mid-sequence (a HAIL_MARY_BOMB, say). A HAIL_MARY_BOMB
            // without a target is given up first, as the throws above.
            let a = PlayerAction::from_u8((e.p[DISPATCH] - 1) as u8);
            if a == PlayerAction::RemoveConfusion {
                return Flow::Next;
            }
            if a == PlayerAction::HailMaryBomb && target == NO_PLAYER {
                pos.g.stalling = false;
                fx.publish(ParamKey::EndPlayerAction, 1);
                return Flow::Goto(label);
            }
            fx.publish(ParamKey::DispatchPlayerAction, a as i32);
            return if standing_up { Flow::Next } else { Flow::Goto(label) };
        }
        // (m37 r9) A pinned player that can gaze (`UtilPlayer::can_gaze`: his Hypnotic Gaze, the
        // only bb2025 skill with `inflictsConfusion`, unused, and he is active): EndSelecting
        // would turn the MOVE back into the Select wait, so the engine ends the action here
        // (`pinned_gazer`), as for a standing player with no square to step into.
        let ps = pos.board.state(slot);
        let pinned_gazer = ps.is_some_and(|ps| ps.is_pinned() && ps.is_active())
            && pos.players[slot as usize].has_skill(SkillId::HypnoticGaze)
            && !pos.used[slot as usize].has(SkillId::HypnoticGaze);
        if pinned_gazer {
            fx.publish(ParamKey::EndPlayerAction, 1);
            return Flow::Goto(label);
        }
        if standing_up {
            match no_step(pos, slot) {
                Ok(true) => {
                    fx.publish(ParamKey::EndPlayerAction, 1);
                    return Flow::Goto(label);
                }
                Ok(false) => {}
                Err(Unported(_)) => {
                    // (a) `no_step` never errs.
                    debug_assert!(false, "no_step refused");
                    return Flow::Unported;
                }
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
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};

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

    /// (m37 r10) step_init_selecting.rs :1907-1921, the dispatch tail for an action no arm
    /// names (a step loaded with it): REMOVE_CONFUSION the next step and no dispatch; another
    /// action its dispatch alone, the label (the next step standing up); a HAIL_MARY_BOMB with
    /// nobody given up as the throws are (:1717-1733).
    #[test]
    fn the_other_dispatches_take_the_engine_tail() {
        let run = |a: PlayerAction, target: i16, standing_up: bool| {
            let mut c = game();
            c.pos.acting.slot = ATT;
            c.pos.acting.action = Some(PlayerAction::Move);
            c.pos.acting.set_flag(ap::STANDING_UP, standing_up);
            c.pos.g.stalling = true;
            let mut e = step();
            e.p[DISPATCH] = dispatch_word(a);
            let mut fx = Box::new(Fx::new());
            let flow = execute_step(&mut c.pos, &mut e, &mut fx, target, false);
            (flow, published(&fx), c.pos.g.stalling)
        };
        let label = Flow::Goto(Label::END_SELECTING);
        assert_eq!(run(PlayerAction::RemoveConfusion, NO_PLAYER, false), (Flow::Next, vec![], true));
        let hmb = PlayerAction::HailMaryBomb as i32;
        assert_eq!(run(PlayerAction::HailMaryBomb, DEF as i16, false), (label, vec![(ParamKey::DispatchPlayerAction, hmb)], true));
        assert_eq!(run(PlayerAction::HailMaryBomb, DEF as i16, true), (Flow::Next, vec![(ParamKey::DispatchPlayerAction, hmb)], true));
        assert_eq!(run(PlayerAction::HailMaryBomb, NO_PLAYER, false), (label, vec![(ParamKey::EndPlayerAction, 1)], false));
        // (m37 r11) :1845-1847: a FOUL with a target publishes FOUL_DEFENDER_ID; without one
        // the dispatch alone (InitFouling then waits for the foul command).
        let foul = PlayerAction::Foul as i32;
        assert_eq!(run(PlayerAction::Foul, DEF as i16, false), (label, vec![(ParamKey::DispatchPlayerAction, foul), (ParamKey::FoulDefenderId, DEF as i32)], true));
        assert_eq!(run(PlayerAction::Foul, NO_PLAYER, false), (label, vec![(ParamKey::DispatchPlayerAction, foul)], true));
        assert_eq!(run(PlayerAction::Foul, NO_PLAYER, true), (Flow::Next, vec![(ParamKey::DispatchPlayerAction, foul)], true));
    }

    /// The engine's CLIENT_USE_FUMBLEROOSKIE arm (:337-346, no test of its own): the held ball
    /// of a MOVE player starts to move, the mark is pending, the step waits on.
    #[test]
    fn the_fumblerooskie_drops_the_held_ball() {
        let mut c = game();
        c.pos.acting.slot = ATT;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball = Coord::new(5, 5);
        let mut e = step();
        let before = e;
        let a = Action::new(act::USE_SKILL, 1, crate::enums::SkillId::Fumblerooskie as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Continue);
        assert!(c.pos.g.ball_moving && c.pos.acting.flag(crate::state::ap::FUMBLEROOSKIE_PENDING));
        assert_eq!(e, before);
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

    /// The special-block arm of `client_activate_player` (STAB with its defender): the acting
    /// action is STAB, BLOCK is dispatched at once, and `execute_step` publishes the dispatch,
    /// the defender and USING_STAB, then the alternate label.
    #[test]
    fn a_stab_with_its_defender_is_dispatched_as_a_block_with_the_stab() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::Stab as i16 | (DEF as i16) << 8);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(c.dice.calls, 0);
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::Stab)));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::DispatchPlayerAction, PlayerAction::Block as i32),
                (ParamKey::BlockDefenderId, DEF as i32),
                (ParamKey::UsingStab, 1),
                (ParamKey::UseAlternateLabel, 1),
            ]
        );
        assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(PlayerAction::Block)));
    }

    /// The special-block arm without a defender (CHAINSAW, STAB, PROJECTILE_VOMIT, BREATHE_FIRE
    /// declared alone): the acting action is the declared one, BLOCK is dispatched at once with
    /// neither a defender nor a block kind, and no alternate label.
    #[test]
    fn a_block_alternative_without_a_defender_is_dispatched_as_a_bare_block() {
        for declared in [PlayerAction::Chainsaw, PlayerAction::Stab, PlayerAction::ProjectileVomit, PlayerAction::BreatheFire] {
            let mut c = game();
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(c.dice.calls, 0);
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
            assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Block as i32)]);
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(PlayerAction::Block)));
        }
    }

    /// The special-block arm for BREATHE_FIRE: dispatched as a BLOCK with USING_BREATHE_FIRE.
    #[test]
    fn a_fire_with_its_defender_is_dispatched_as_a_block_with_the_fire() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::BreatheFire as i16 | (DEF as i16) << 8);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::BreatheFire)));
        let out = published(&fx);
        assert_eq!(out[..2], [(ParamKey::DispatchPlayerAction, PlayerAction::Block as i32), (ParamKey::BlockDefenderId, DEF as i32)]);
        assert!(out.contains(&(ParamKey::UsingBreatheFire, 1)));
        assert_eq!(out.last(), Some(&(ParamKey::UseAlternateLabel, 1)));
    }

    /// `a_parked_gaze_takes_the_gaze_command` (the declaration and CLIENT_GAZE in one): the
    /// action is GAZE, GAZE is dispatched (not forced) with the victim, the step jumps to its
    /// label; a prone gazer stands up first (the next step).
    #[test]
    fn a_gaze_with_its_victim_is_dispatched() {
        for prone in [false, true] {
            let mut c = game();
            if prone {
                c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
            }
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::Gaze as i16 | (DEF as i16) << 8);
            let want = if prone { Flow::Next } else { Flow::Goto(Label::END_SELECTING) };
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), want);
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::Gaze)));
            assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Gaze as i32), (ParamKey::GazeVictimId, DEF as i32)]);
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(PlayerAction::Gaze)));
            assert_eq!(c.dice.calls, 0);
        }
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

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// `team_mates_wisdom_dispatches_from_a_parked_declaration`, `a_bridged_skill_declaration_keeps_the_defender`
    /// (BLACK_INK, :878-885; 12-25) (and the RAIDING_PARTY and AUTO_GAZE_ZOAT, BALEFUL_HEX and
    /// THEN_I_STARTED_BLASTIN arms, :926-951, :962-971, :982-992): the action is MOVE, the
    /// skill's action is dispatched with `forceGotoOnDispatch`, the step jumps to its label, the
    /// game's defender stays; a prone player stands up first (the Select sequence runs on).
    #[test]
    fn wisdom_and_raiding_party_dispatch_at_once() {
        for declared in [
            PlayerAction::WisdomOfTheWhiteDwarf,
            PlayerAction::RaidingParty,
            PlayerAction::AutoGazeZoat,
            PlayerAction::BlackInk,
            PlayerAction::BalefulHex,
            PlayerAction::CatchOfTheDay,
            PlayerAction::LookIntoMyEyes,
            PlayerAction::ThenIStartedBlastin,
        ] {
            for prone in [false, true] {
                let mut c = game();
                c.pos.g.original_bombardier = ATT;
                c.pos.g.defender = 45;
                if prone {
                    c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
                }
                let mut e = step();
                let mut fx = Box::new(Fx::new());
                let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
                let want = if prone { Flow::Next } else { Flow::Goto(Label::END_SELECTING) };
                assert_eq!(command(&mut c, &mut e, &a, &mut fx), want, "{declared:?}");
                assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::Move)));
                assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, declared as i32)]);
                assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(declared)));
                assert_eq!(c.pos.g.original_bombardier, NO_SLOT);
                assert_eq!(c.pos.g.defender, 45);
                assert_eq!(c.dice.calls, 0);
            }
        }
    }

    /// step_init_selecting.rs `use_skill_with_stab_property_dispatches_treacherous` (its
    /// ActivatePlayer half; the UseSkill half at a parked declaration is not ported), the
    /// TREACHEROUS arm :993-999: the action is PASS_MOVE, TREACHEROUS is dispatched with
    /// `forceGotoOnDispatch`, the bombardier is reset; a prone player stands up first.
    #[test]
    fn a_treacherous_declaration_dispatches_at_once() {
        for prone in [false, true] {
            let mut c = game();
            c.pos.g.original_bombardier = ATT;
            if prone {
                c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
            }
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Treacherous as i16);
            let want = if prone { Flow::Next } else { Flow::Goto(Label::END_SELECTING) };
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), want);
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::PassMove)));
            assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Treacherous as i32)]);
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(PlayerAction::Treacherous)));
            assert_eq!(c.pos.g.original_bombardier, NO_SLOT);
        }
    }

    /// The general arm for STAND_UP, STAND_UP_BLITZ and KICK_EM_BLITZ (the engine step's
    /// `kick_em_blitz_declaration_force_dispatches_kick_em_blitz` and the general tail): the action is declared, it
    /// is its own dispatch (forced for KICK_EM_BLITZ only), the bombardier is reset; a prone
    /// player goes on to the Select sequence's stand-up, a standing one to the label. A folded
    /// target is never published.
    #[test]
    fn the_stand_up_and_kick_em_declarations_dispatch_themselves() {
        for declared in [PlayerAction::StandUp, PlayerAction::StandUpBlitz, PlayerAction::KickEmBlitz] {
            for prone in [false, true] {
                let mut c = game();
                c.pos.g.original_bombardier = ATT;
                if prone {
                    c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
                }
                let mut e = step();
                let mut fx = Box::new(Fx::new());
                let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
                let want = if prone { Flow::Next } else { Flow::Goto(Label::END_SELECTING) };
                assert_eq!(command(&mut c, &mut e, &a, &mut fx), want, "{declared:?} {prone}");
                assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
                assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, declared as i32)]);
                let forced = (declared == PlayerAction::KickEmBlitz) as i16;
                assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (forced, dispatch_word(declared)));
                assert_eq!(c.pos.g.original_bombardier, NO_SLOT);
                assert_eq!(c.pos.acting.flag(ap::STANDING_UP), prone);
            }
        }
    }

    /// The second pass of a blitz: ATT is acting with BLITZ_MOVE, DEF is the chosen target.
    fn second_pass() -> Ctx<SeededDice> {
        use crate::state::{ts, TargetSel};
        let mut c = game();
        c.pos.acting.slot = ATT;
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        c.pos.folded_blitz_target = DEF;
        c
    }

    /// (m37 r9) step_init_selecting.rs `start` :141 / `start_after_blitz_continuation`: BLITZ_MOVE
    /// without a target selection is no second pass; no arm names it, so the acting player is
    /// retired (marked acted only if he did something) and the step waits for an activation.
    #[test]
    fn a_blitz_move_without_a_target_retires_the_player() {
        for moved in [false, true] {
            let mut c = game();
            c.pos.acting.slot = ATT;
            c.pos.acting.action = Some(PlayerAction::BlitzMove);
            c.pos.acting.set_flag(ap::HAS_MOVED, moved);
            assert_eq!(start(&mut c, &mut step(), &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!(c.pos.acting.slot, NO_SLOT);
            assert_eq!(c.pos.active_turn().has_acted(ATT), moved);
        }
    }

    /// (m37 r9) `execute_step` :1794-1804 (`pinned_gazer`): a MOVE dispatch of a pinned (rooted or
    /// chomped) active player with an unused Hypnotic Gaze ends the action at once (EndSelecting
    /// would turn it back into the Select wait); a used gaze, or no pin, dispatches the MOVE.
    #[test]
    fn a_pinned_gazer_ends_the_action() {
        use crate::pstate::{BIT_CHOMPED, BIT_ROOTED};
        for (pin, used, want_end) in [(BIT_ROOTED, false, true), (BIT_CHOMPED, false, true), (BIT_ROOTED, true, false), (0, false, false)] {
            let mut c = game();
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::HypnoticGaze);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE | pin));
            if used {
                c.pos.used[ATT as usize].insert(SkillId::HypnoticGaze);
            }
            c.pos.acting.slot = ATT;
            c.pos.acting.action = Some(PlayerAction::Move);
            let mut e = step();
            e.p[DISPATCH] = dispatch_word(PlayerAction::Move);
            let mut fx = Box::new(Fx::new());
            assert_eq!(execute_step(&mut c.pos, &mut e, &mut fx, NO_PLAYER, false), Flow::Goto(Label::END_SELECTING));
            let want = if want_end { (ParamKey::EndPlayerAction, 1) } else { (ParamKey::DispatchPlayerAction, PlayerAction::Move as i32) };
            assert_eq!(published(&fx), vec![want], "{pin:#x} {used}");
        }
    }

    /// `activate_player_blitz_without_target_dispatches_blitz_select`: the action is BLITZ_MOVE,
    /// BLITZ_SELECT is dispatched and the step jumps to its label, also for a prone player.
    #[test]
    fn a_blitz_declaration_dispatches_the_target_selection() {
        for prone in [false, true] {
            let mut c = game();
            if prone {
                c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
            }
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Blitz as i16);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::BlitzMove)));
            assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::BlitzSelect as i32)]);
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (1, dispatch_word(PlayerAction::BlitzSelect)));
            assert_eq!(c.pos.acting.flag(ap::STANDING_UP), prone);
            assert!(c.pos.target.is_none());
            assert!(!c.pos.active_turn().flag(crate::state::td::BLITZ_USED));
            assert_eq!(c.dice.calls, 0);
        }
        // With the blitz of the turn used the player is skipped.
        let mut c = game();
        c.pos.active_turn().set_flag(crate::state::td::BLITZ_USED, true);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Blitz as i16);
        assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Continue);
        assert_eq!(c.pos.acting.slot, NO_SLOT);
    }

    /// engine: step_init_selecting.rs::activate_prone_player_blitz_no_target_suppresses_standup:
    /// the prone player is already the acting player (no new player), so the blitz declaration
    /// does not stand him up; BLITZ_SELECT goes to the label.
    #[test]
    fn a_prone_acting_player_declaring_a_blitz_does_not_stand_up() {
        let mut c = game();
        c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
        c.pos.acting.slot = ATT;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Blitz as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert!(!c.pos.acting.flag(ap::STANDING_UP));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::BlitzSelect as i32)]);
    }

    /// engine: step_init_selecting.rs::the_blitz_block_settles_the_blood_lust_move_stack_debt
    #[test]
    fn the_blitz_block_settles_the_blood_lust_move_stack_debt() {
        let mut c = second_pass();
        c.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::BLOCK, DEF as i16, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert!(!c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK));
    }

    /// A gaze declared without a victim: the action is GAZE_MOVE, the stalling mark is reset
    /// and the action ends.
    #[test]
    fn a_gaze_without_a_victim_is_declared_and_given_up() {
        let mut c = game();
        c.pos.g.stalling = true;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Gaze as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::GazeMove)));
        assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
        assert_eq!(e.p[END_PLAYER_ACTION], 1);
        assert!(!c.pos.g.stalling);
        assert_eq!(c.dice.calls, 0);
    }

    /// `throw_keg_activation_without_target_deselects`: a keg without a target is never
    /// declared, the action ends; with one (the folded declaration) the action is THROW_KEG,
    /// the dispatch THROW_KEG (not forced) with TARGET_PLAYER_ID.
    #[test]
    fn the_keg_is_dispatched_with_its_target_or_given_up() {
        let mut c = game();
        c.pos.g.original_bombardier = ATT;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::ThrowKeg as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(c.pos.acting.action, None);
        assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
        assert_eq!(c.pos.g.original_bombardier, NO_SLOT);
        assert!(fx.pushed().is_empty());

        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::ThrowKeg as i16 | (DEF as i16) << 8);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::ThrowKeg)));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::DispatchPlayerAction, PlayerAction::ThrowKeg as i32), (ParamKey::TargetPlayerId, DEF as i32)]
        );
        assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(PlayerAction::ThrowKeg)));
        assert_eq!(c.dice.calls, 0);
    }

    /// `blitz_move_with_target_waits`, `client_block_with_target_selection_dispatches_blitz`:
    /// the second pass waits; the block dispatches BLITZ with the folded target (taken), then
    /// the command's defender, the five block kinds and the alternate label.
    #[test]
    fn the_block_of_a_blitz_dispatches_the_blitz() {
        let mut c = second_pass();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((c.pos.acting.slot, c.pos.folded_blitz_target), (ATT, DEF));
        // A block that names the acting player is refused.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK, ATT as i16, 0), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert_eq!(c.pos.folded_blitz_target, DEF);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK, DEF as i16, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32),
                (ParamKey::BlockDefenderId, DEF as i32),
                (ParamKey::BlockDefenderId, DEF as i32),
                (ParamKey::UsingStab, 0),
                (ParamKey::UsingChainsaw, 0),
                (ParamKey::UsingVomit, 0),
                (ParamKey::UsingBreatheFire, 0),
                (ParamKey::UsingChomp, 0),
                (ParamKey::UseAlternateLabel, 1),
            ]
        );
        assert_eq!(c.pos.folded_blitz_target, NO_SLOT);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::BlitzMove));
        assert!(c.pos.target.is_some());
        assert_eq!(c.dice.calls, 0);
    }

    /// engine: step_init_selecting.rs::gored_blitzer_second_pass_asks_for_the_blitz_block_choice:
    /// a blitzer with an unused skill that adds a block die is asked which block to throw (the
    /// step waits); the plain block is the CLIENT_BLOCK of the selected target, declining the
    /// skill is the same block, using it (the die of the block roll) is unported, a selection
    /// leaves the question open. A used skill asks nothing (`blitz_block_skill`).
    #[test]
    fn a_block_die_skill_on_the_second_pass_asks_for_the_block() {
        use crate::enums::SkillId;
        let gored = || {
            let mut c = second_pass();
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::GoredByTheBull);
            c.pos.players[ATT as usize].set_skills(skills);
            c
        };
        let mut c = gored();
        assert!(blitz_block_skill(&c.pos));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        let block = vec![
            (ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32),
            (ParamKey::BlockDefenderId, DEF as i32),
            (ParamKey::BlockDefenderId, DEF as i32),
            (ParamKey::UsingStab, 0),
            (ParamKey::UsingChainsaw, 0),
            (ParamKey::UsingVomit, 0),
            (ParamKey::UsingBreatheFire, 0),
            (ParamKey::UsingChomp, 0),
            (ParamKey::UseAlternateLabel, 1),
        ];
        for a in [Action::new(act::BLOCK, DEF as i16, 0), Action::new(act::USE_SKILL, 0, SkillId::GoredByTheBull as i16)] {
            let mut c = gored();
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(published(&fx), block);
        }
        // Using it (`gored_use_skill_adds_the_die_and_dispatches_blitz`,
        // `gored_on_a_three_dice_block_records_nothing`): ST 3 against ST 3 is one die, the
        // skill goes into the selection's used skills (not the acting player's); ST 3 against
        // ST 1 is three dice, nothing is recorded; both dispatch BLITZ with the alternate label
        // false.
        let used = vec![
            (ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32),
            (ParamKey::BlockDefenderId, DEF as i32),
            (ParamKey::BlockDefenderId, DEF as i32),
            (ParamKey::UsingStab, 0),
            (ParamKey::UsingChainsaw, 0),
            (ParamKey::UsingVomit, 0),
            (ParamKey::UseAlternateLabel, 0),
        ];
        let a = Action::new(act::USE_SKILL, 1, SkillId::GoredByTheBull as i16);
        for (st, recorded) in [(3, true), (1, false)] {
            let mut c = gored();
            c.pos.players[DEF as usize].stats[stat::ST] = st;
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(published(&fx), used, "ST {st}");
            assert_eq!(c.pos.target.unwrap().used_skills.has(SkillId::GoredByTheBull), recorded, "ST {st}");
            assert!(!c.pos.acting.used_skills.has(SkillId::GoredByTheBull));
            assert_eq!(c.dice.calls, 0);
        }
        // A skill without the property is not ported.
        let mut c = gored();
        let other = Action::new(act::USE_SKILL, 1, SkillId::Block as i16);
        assert_eq!(command(&mut c, &mut step(), &other, &mut Fx::new()), Flow::Unported);
        let mut c = gored();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::SELECT_PLAYER, DEF as i16, 0), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert!(blitz_block_skill(&c.pos));
        // Used by the acting player, or by the player: no question.
        let mut c = gored();
        c.pos.acting.used_skills.insert(SkillId::GoredByTheBull);
        assert!(!blitz_block_skill(&c.pos));
        let mut c = gored();
        c.pos.used[ATT as usize].insert(SkillId::GoredByTheBull);
        assert!(!blitz_block_skill(&c.pos));
    }

    /// `deselect_hands_an_unused_blitz_back`: the blitz is unused again, the player has the
    /// state from before the activation and has not moved; the selection itself stays. A
    /// committed selection asks for the confirmation and changes nothing.
    #[test]
    fn the_deselect_hands_an_unused_blitz_back() {
        let old = PState(PRONE | BIT_ACTIVE);
        let mut c = second_pass();
        c.pos.set_blitz_used(true);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.acting.current_move = 3;
        c.pos.target.as_mut().unwrap().old_state = Some(old);
        c.pos.g.stalling = true;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
        let t = *c.pos.active_turn();
        assert!(!t.flag(crate::state::td::BLITZ_USED));
        assert_eq!(t.blitzing, NO_SLOT);
        assert_eq!(c.pos.board.state(ATT), Some(old));
        assert_eq!(c.pos.acting.current_move, 0);
        assert!(!c.pos.acting.flag(ap::HAS_MOVED) && !c.pos.acting.flag(ap::STANDING_UP));
        assert!(c.pos.target.is_some());
        assert!(!c.pos.g.stalling);

        let mut c = second_pass();
        c.pos.set_blitz_used(true);
        c.pos.target.as_mut().unwrap().committed = true;
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert!(c.pos.active_turn().flag(crate::state::td::BLITZ_USED));
        assert_eq!(e, step());

        // A blitzer who has moved keeps the blitz used.
        let mut c = second_pass();
        c.pos.set_blitz_used(true);
        c.pos.acting.current_move = 2;
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Goto(Label::END_SELECTING));
        assert!(c.pos.active_turn().flag(crate::state::td::BLITZ_USED));
    }

    /// step_init_selecting.rs `a_throw_team_mate_without_a_team_mate_resets_stalling`, and the
    /// same no-target deselect of `execute_step` for KICK_TEAM_MATE, PASS and HAND_OVER: the
    /// player is acting with the declared action, the action is given up (END_PLAYER_ACTION to
    /// the label), the stalling mark is down, and a prone team-mate thrower does not stand up.
    #[test]
    fn a_throw_without_a_target_is_given_up() {
        use crate::state::td;
        for (declared, used) in [
            (PlayerAction::ThrowTeamMate, td::TTM_USED),
            (PlayerAction::KickTeamMate, td::KTM_USED),
            (PlayerAction::Pass, td::PASS_USED),
            (PlayerAction::HandOver, td::HAND_OVER_USED),
        ] {
            for prone in [false, true] {
                let mut c = game();
                c.pos.g.stalling = true;
                if prone {
                    c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
                }
                let mut e = step();
                let mut fx = Box::new(Fx::new());
                let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
                assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING), "{declared:?}");
                assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
                assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
                assert!(!c.pos.g.stalling);
                assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(declared)));
                let team_mate = matches!(declared, PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate);
                assert_eq!(c.pos.acting.flag(ap::STANDING_UP), prone && !team_mate, "{declared:?}");
                assert!(c.pos.acting.flag(ap::WAS_PRONE) == prone);
                assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(MOVING));
                assert_eq!(c.dice.calls, 0);
            }
            // The action of the turn is used up: the player is skipped.
            let mut c = game();
            c.pos.active_turn().set_flag(used, true);
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
            assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Continue);
            assert_eq!(c.pos.acting.slot, NO_SLOT);
        }
        // With a target selection the declaration is not ported.
        let mut c = game();
        c.pos.target = Some(crate::state::TargetSel::NEW);
        let a = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Pass as i16);
        assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Unported);
    }

    /// step_init_selecting.rs: a THROW_TEAM_MATE declared with the team-mate (the test that
    /// asserts `ThrownPlayerId(Some("p2"))` is published): the dispatch and the thrown player
    /// go to EndSelecting, the step jumps to its label; a prone thrower does not stand up.
    #[test]
    fn a_throw_team_mate_with_the_team_mate_is_dispatched() {
        const MATE: i16 = 2;
        for prone in [false, true] {
            let mut c = game();
            c.pos.g.stalling = true;
            if prone {
                c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
            }
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::ThrowTeamMate as i16 | MATE << 8);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(
                published(&fx),
                vec![(ParamKey::DispatchPlayerAction, PlayerAction::ThrowTeamMate as i32), (ParamKey::ThrownPlayerId, MATE as i32)]
            );
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::ThrowTeamMate)));
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(PlayerAction::ThrowTeamMate)));
            assert!(!c.pos.acting.flag(ap::STANDING_UP));
            assert!(c.pos.g.stalling);
            assert_eq!(c.dice.calls, 0);
        }
        // The throw of the turn is used up: the player is skipped. Other actions: unported.
        let mut c = game();
        c.pos.active_turn().set_flag(crate::state::td::TTM_USED, true);
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::ThrowTeamMate as i16 | MATE << 8);
        assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.acting.slot, NO_SLOT);
        // step_init_selecting.rs `KickTeamMate => ThrownPlayerId(Some(def)), IsKickedPlayer(true)`:
        // a kick declared with the team-mate dispatches KICK_TEAM_MATE with the thrown player
        // and IS_KICKED_PLAYER; the kick of the turn used up skips the player.
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::KickTeamMate as i16 | MATE << 8);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::DispatchPlayerAction, PlayerAction::KickTeamMate as i32),
                (ParamKey::ThrownPlayerId, MATE as i32),
                (ParamKey::IsKickedPlayer, 1)
            ]
        );
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::KickTeamMate)));
        let mut c = game();
        c.pos.active_turn().set_flag(crate::state::td::KTM_USED, true);
        assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Continue);
    }

    /// A PASS or HAND_OVER declared with the receiver: the dispatch and the receiver's square
    /// go to EndSelecting (`TargetCoordinate(coord)` of the folded target). A receiver without
    /// a square is not played.
    #[test]
    fn a_pass_with_the_receiver_is_dispatched() {
        const MATE: i16 = 2;
        for declared in [PlayerAction::Pass, PlayerAction::HandOver] {
            let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, declared as i16 | MATE << 8);
            assert_eq!(command(&mut game(), &mut step(), &a, &mut Fx::new()), Flow::Unported);
            let mut c = game();
            c.pos.board.set_coord(MATE as Slot, Coord::new(2, 2));
            c.pos.board.set_state(MATE as Slot, PState(STANDING | BIT_ACTIVE));
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(
                published(&fx),
                vec![(ParamKey::DispatchPlayerAction, declared as i32), (ParamKey::TargetCoordinate, Coord::new(2, 2).pack() as i32)]
            );
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
            assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(declared)));
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// ALL_YOU_CAN_EAT with the player whose square the first bomb flies to (the general tail:
    /// `is_bomb` sets the bombardier and commits to two bombs, the action is stored as its
    /// delegate, the delegate THROW_BOMB is dispatched with the square).
    #[test]
    fn all_you_can_eat_dispatches_the_first_bomb() {
        const MATE: i16 = 41;
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::AllYouCanEat as i16 | MATE << 8);
        let mut c = game();
        c.pos.board.set_coord(MATE as Slot, Coord::new(9, 2));
        c.pos.board.set_state(MATE as Slot, PState(STANDING | BIT_ACTIVE));
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::DispatchPlayerAction, PlayerAction::ThrowBomb as i32), (ParamKey::TargetCoordinate, Coord::new(9, 2).pack() as i32)]
        );
        assert_eq!((c.pos.g.original_bombardier, c.pos.g.throw_two_bombs), (ATT, Some(true)));
        assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(PlayerAction::ThrowBomb)));
        assert_eq!(c.dice.calls, 0);
    }

    /// The MOVE forms (step_init_selecting.rs, the general tail of the ActivatePlayer arm with
    /// `pa.delegate().unwrap_or(pa)` as the dispatch): the player is acting with PASS_MOVE or
    /// HAND_OVER_MOVE, the action is dispatched alone to the label (a prone player stands up in
    /// the Select sequence first), the stalling mark stays. PUNT the same way
    /// (`a_force_dispatch_declaration_dispatches_at_once`). SECURE_THE_BALL the same way (the
    /// general tail; `execute_step` gives it no target parameter; once a turn by
    /// `TurnActionLimitService`).
    #[test]
    fn a_pass_move_is_dispatched_without_a_target() {
        use crate::state::td;
        for (declared, used) in [
            (PlayerAction::PassMove, td::PASS_USED),
            (PlayerAction::HandOverMove, td::HAND_OVER_USED),
            (PlayerAction::Punt, td::PUNT_USED),
            (PlayerAction::SecureTheBall, td::SECURE_THE_BALL_USED),
        ] {
            for prone in [false, true] {
                let mut c = game();
                c.pos.g.stalling = true;
                if prone {
                    c.pos.board.set_state(ATT, PState(PRONE | BIT_ACTIVE));
                }
                let mut e = step();
                let mut fx = Box::new(Fx::new());
                let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
                let want = if prone { Flow::Next } else { Flow::Goto(Label::END_SELECTING) };
                assert_eq!(command(&mut c, &mut e, &a, &mut fx), want, "{declared:?}");
                assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, declared as i32)]);
                assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
                assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, dispatch_word(declared)));
                assert!(c.pos.g.stalling);
                assert_eq!(c.pos.acting.flag(ap::STANDING_UP), prone);
                assert_eq!(c.dice.calls, 0);
            }
            let mut c = game();
            c.pos.active_turn().set_flag(used, true);
            let a = Action::new(act::ACTIVATE, ATT as i16, declared as i16);
            assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Continue);
            assert_eq!(c.pos.acting.slot, NO_SLOT);
        }
    }

    /// The fired MOVE form with its receiver (`split_fired`): the MOVE form is declared first,
    /// then the PASS or HAND_OVER is dispatched with the receiver's square.
    #[test]
    fn a_fired_pass_move_is_the_pass_with_its_receiver() {
        const MATE: i16 = 2;
        for declared in [PlayerAction::Pass, PlayerAction::HandOver] {
            let mut c = game();
            c.pos.board.set_coord(MATE as Slot, Coord::new(2, 2));
            c.pos.board.set_state(MATE as Slot, PState(STANDING | BIT_ACTIVE));
            let mut plain = Box::new(Ctx { pos: c.pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY });
            let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, declared as i16 | MATE << 8 | act::FIRED);
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
            assert_eq!(
                published(&fx),
                vec![(ParamKey::DispatchPlayerAction, declared as i32), (ParamKey::TargetCoordinate, Coord::new(2, 2).pack() as i32)]
            );
            assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(declared)));
            // The same position as the plain declaration with the receiver.
            let b = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, declared as i16 | MATE << 8);
            assert_eq!(command(&mut plain, &mut step(), &b, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
            assert!(c.pos.acting == plain.pos.acting && c.pos.g == plain.pos.g);
        }
        // Only a pass or a hand-over has a fired form.
        let a = Action::new(act::ACTIVATE_WITH_TARGET, ATT as i16, PlayerAction::ThrowTeamMate as i16 | MATE << 8 | act::FIRED);
        assert_eq!(command(&mut game(), &mut step(), &a, &mut Fx::new()), Flow::Unported);
    }

    /// step_init_selecting.rs CLIENT_USE_SKILL `canIgnoreJumpModifiers` arm (:1397-1404, Java
    /// bb2025 :403): the acting player jumps without modifiers and the jump squares are the move
    /// squares; the step waits on (`setJumpsWithoutModifiers(true)` sets `jumping` as well when
    /// the flag changes). Another skill without an arm of its own: unported.
    #[test]
    fn bounding_leap_jumps_without_modifiers() {
        let mut c = game();
        c.pos.acting.slot = ATT;
        c.pos.acting.action = Some(PlayerAction::Move);
        let mut e = step();
        let a = Action::new(act::USE_SKILL, 1, SkillId::BoundingLeap as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut Box::new(Fx::new())), Flow::Continue);
        assert!(c.pos.acting.flag(ap::JUMPS_WITHOUT_MODIFIERS));
        assert!(c.pos.acting.flag(ap::JUMPING));
        let mut want = game();
        want.pos.acting = c.pos.acting;
        crate::moves::update_move_squares(&mut want.pos, true).unwrap();
        assert_eq!(c.pos.move_squares.as_slice(), want.pos.move_squares.as_slice());
        let other = Action::new(act::USE_SKILL, 1, SkillId::Block as i16);
        assert_eq!(command(&mut c, &mut step(), &other, &mut Box::new(Fx::new())), Flow::Unported);
    }

    fn with_skill(skill: SkillId) -> Ctx<SeededDice> {
        let mut c = game();
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(skill);
        c.pos.players[ATT as usize].set_skills(skills);
        c.pos.players = c.pos.players.with_own_grants();
        c
    }

    /// step_init_selecting.rs `apply_avoid_dodging` (the IncorporealMove pair; the engine's
    /// CLIENT_USE_SKILL `canAvoidDodging` arm, :1509-1531): the MOVE parks as a plain one, the
    /// player holds the enhancement (`ignoreTacklezonesWhenMoving`) and Incorporeal is used.
    /// Without an unused Incorporeal the declaration is the plain MOVE.
    #[test]
    fn an_incorporeal_move_parks_with_the_enhancement() {
        let a = Action::new(act::ACTIVATE_SKILL_MOVE, ATT as i16, act::SKILL_MOVE_INCORPOREAL);
        let mut c = with_skill(SkillId::Incorporeal);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::Move)));
        assert_eq!((e.p[FORCE_GOTO], e.p[DISPATCH]), (0, NO_ACTION));
        assert_eq!(c.pos.players.grant(), Some(crate::players::Grant { slot: ATT, skill: SkillId::Incorporeal }));
        assert!(c.pos.players[ATT as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING));
        assert!(c.pos.acting.used_skills.has(SkillId::Incorporeal));
        // The deselect of the unmoved player (`remove_avoid_dodging`): the enhancement goes and
        // the skill is unused again; a moved player keeps both.
        let mut moved = Box::new(Ctx { pos: c.pos, dice: SeededDice::new(1), path: Path::EMPTY });
        let end = Action::new(act::END_PLAYER_ACTION, 0, 0);
        assert_eq!(command(&mut c, &mut e, &end, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        assert_eq!(c.pos.players.grant(), None);
        assert!(!c.pos.players[ATT as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING));
        assert!(!c.pos.used[ATT as usize].has(SkillId::Incorporeal));
        moved.pos.acting.current_move = 1;
        assert_eq!(command(&mut moved, &mut step(), &end, &mut Fx::new()), Flow::Goto(Label::END_SELECTING));
        assert!(moved.pos.players.grant().is_some());
        // The plain MOVE: the same acting player, no grant.
        let mut plain = game();
        let mut c = game();
        assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Continue);
        let m = Action::new(act::ACTIVATE, ATT as i16, PlayerAction::Move as i16);
        assert_eq!(command(&mut plain, &mut step(), &m, &mut Fx::new()), Flow::Continue);
        assert!(c.pos.acting == plain.pos.acting && c.pos.g == plain.pos.g);
        assert_eq!(c.pos.players.grant(), None);
        // Used already: the plain MOVE.
        let mut c = with_skill(SkillId::Incorporeal);
        c.pos.used[ATT as usize].insert(SkillId::Incorporeal);
        assert_eq!(command(&mut c, &mut step(), &a, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.players.grant(), None);
        // A table without the grant: impossible (m37 r18, class a: every table makes the grant),
        // debug-asserted, refused.
        let mut c = game();
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Incorporeal);
        c.pos.players[ATT as usize].set_skills(skills);
        crate::entry::assert_impossible(Flow::Unported, || command(&mut c, &mut step(), &a, &mut Fx::new()));
    }

    /// step_init_selecting.rs `shot_to_nothing_declaration_is_pass_move_plus_use_skill` and
    /// `use_skill_hail_mary_adds_report` (`use_gain_hail_mary_skill`, :1533-1544): PASS_MOVE is declared and dispatched as a
    /// plain one, then the player holds Hail Mary Pass from Shot to Nothing, which is not marked
    /// used. The fired form declares PASS_MOVE and the PASS with its receiver.
    #[test]
    fn shot_to_nothing_declares_the_pass_move_with_hail_mary() {
        let g = Some(crate::players::Grant { slot: ATT, skill: SkillId::ShotToNothing });
        let a = Action::new(act::ACTIVATE_SKILL_MOVE, ATT as i16, act::SKILL_MOVE_SHOT_TO_NOTHING);
        let mut c = with_skill(SkillId::ShotToNothing);
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::PassMove as i32)]);
        assert_eq!((c.pos.acting.slot, c.pos.acting.action), (ATT, Some(PlayerAction::PassMove)));
        assert_eq!(c.pos.players.grant(), g);
        assert!(c.pos.players[ATT as usize].has_skill(SkillId::HailMaryPass));
        assert!(!c.pos.acting.used_skills.has(SkillId::ShotToNothing) && !c.pos.used[ATT as usize].has(SkillId::ShotToNothing));
        // The fired form.
        const MATE: i16 = 2;
        let mut c = with_skill(SkillId::ShotToNothing);
        c.pos.board.set_coord(MATE as Slot, Coord::new(2, 2));
        c.pos.board.set_state(MATE as Slot, PState(STANDING | BIT_ACTIVE));
        let f = Action::new(act::ACTIVATE_SKILL_MOVE, ATT as i16, act::SKILL_MOVE_SHOT_TO_NOTHING_FIRED | MATE << 8);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &f, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32), (ParamKey::TargetCoordinate, Coord::new(2, 2).pack() as i32)]
        );
        assert_eq!((c.pos.acting.action, c.pos.players.grant()), (Some(PlayerAction::Pass), g));
        // An unknown kind, or another step: refused.
        let bad = Action::new(act::ACTIVATE_SKILL_MOVE, ATT as i16, 3);
        assert_eq!(command(&mut game(), &mut step(), &bad, &mut Fx::new()), Flow::Unported);
    }

    /// The CLIENT_PASS arm (step_init_selecting.rs :1264-1308; its test
    /// `bomb_rethrow_waits_for_client_pass`, :3242-3276): the parked PASS_MOVE player's throw
    /// becomes PASS and is dispatched straight to EndSelecting with the square; out of range the
    /// dispatch goes alone; a Hail Mary keeps its own action and any square; without an acting
    /// player `execute_step` runs (nothing to dispatch: the step waits).
    #[test]
    fn a_client_pass_of_the_parked_thrower_is_dispatched() {
        let target = Coord::new(8, 5);
        let mut c = game();
        crate::acting::set_player(&mut c.pos, ATT, PlayerAction::PassMove);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::PASS, target.pack(), 0);
        assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32), (ParamKey::TargetCoordinate, target.pack() as i32)]
        );
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Pass));
        assert_eq!(c.dice.calls, 0);
        // Out of range: the dispatch alone.
        let mut c = game();
        crate::acting::set_player(&mut c.pos, ATT, PlayerAction::PassMove);
        let mut fx = Box::new(Fx::new());
        let far = Action::new(act::PASS, Coord::new(25, 5).pack(), 0);
        assert_eq!(command(&mut c, &mut step(), &far, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(published(&fx), vec![(ParamKey::DispatchPlayerAction, PlayerAction::Pass as i32)]);
        // A Hail Mary pass keeps its action, any square is in range.
        let mut c = game();
        crate::acting::set_player(&mut c.pos, ATT, PlayerAction::HailMaryPass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &far, &mut fx), Flow::Goto(Label::END_SELECTING));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::DispatchPlayerAction, PlayerAction::HailMaryPass as i32), (ParamKey::TargetCoordinate, Coord::new(25, 5).pack() as i32)]
        );
        assert_eq!(c.pos.acting.action, Some(PlayerAction::HailMaryPass));
        // Nobody acting: `execute_step` with nothing to dispatch.
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Continue);
        assert!(published(&fx).is_empty());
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
