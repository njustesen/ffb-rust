//! bb2025 `StepEndMoving`: `ffb-engine/src/step/bb2025/move_/step_end_moving.rs`.
//!
//! Ported: `execute_step` (the defender reset, the touchdown and Secure the Ball checks, the
//! end of the action or the turn (branch 1), a non-moving action's own sequence (branch 3), the
//! rest of the path as the next Move sequence (branch 4), the next Move sequence while a move
//! is possible, with every action's own test (branch 5), the end of the action (branch 6)) and
//! the dispatched player action (`do_dispatch_player_action`).
//!
//! The block defender (branch 2: the Ball and Chain player's move into a player) gets the
//! Block sequence; under `allowSpecialBlocksWithBallAndChain` a player with a block
//! alternative against a defender neither prone nor stunned gets it with `ask_for_block_kind`,
//! and the defender is set. A prone thrower passes the throw team-mate test only under
//! `allowSpecialActionsFromProne`.
//!
//! Payload: end turn (bit 0) and the blood lust action (bits 8 to 14), end player action (bit
//! 0) and the block defender (bits 8 to 14), feeding allowed (the value + 1; 0 = `None`),
//! whether a move stack is held (the squares are `Ctx::path`), check forgo, the dispatched
//! action. `move_start` has no JSON key: it lives in `Entry::phase` ([`start_word`]). Not held:
//! the thrown player, the chainsaw and block kind flags, which no fast-core step sets while an
//! EndMoving is on the stack (class a, debug assertions in `set_param`). A move stack without a
//! path and a move start off the pitch cannot come either (m37 r5, class a, a debug assertion in
//! `execute_step`).

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::board::Slot;
use crate::moves::{adjacent_with_tacklezones, find_tacklezones, is_moving, is_next_move_possible, update_move_squares};
use crate::props::prop;
use crate::rules::Ctx;
use crate::select::has_ball;
use crate::seqs::{self, BlitzMoveParams, EndPlayerActionParams, MoveParams};
use crate::stack::Entry;
use crate::state::{ap, opt, Position};
use crate::steps::{Field, FieldKind, NONE, NO_PLAYER};

/// Bit 0: `end_turn`. Bits 8 to 14: `bloodlust_action` (JSON `playerAction`), 0 = none, else the
/// `PlayerAction` discriminant + 1.
pub const END_TURN: usize = 0;
const F_END_TURN: i16 = 1;
const BLOODLUST_SHIFT: u8 = 8;
const BLOODLUST_MASK: i16 = 0x7f << BLOODLUST_SHIFT;
/// Bit 0: `end_player_action`. Bits 8 to 14: `block_defender_id`, 0 = none, else the slot + 1.
pub const END_PLAYER_ACTION: usize = 1;
const F_END_PLAYER_ACTION: i16 = 1;
const DEFENDER_SHIFT: u8 = 8;
const DEFENDER_MASK: i16 = 0x7f << DEFENDER_SHIFT;
/// 0 = `None` (the engine then takes true), 1 = `Some(false)`, 2 = `Some(true)`.
pub const FEEDING_ALLOWED: usize = 2;
/// 1 when the step holds a move stack with squares.
pub const MOVE_STACK: usize = 3;
pub const CHECK_FORGO: usize = 4;

/// The [`start_word`] of a move start that is neither none nor a pitch square.
pub const START_UNHELD: u16 = 511;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", END_TURN, 0),
    Field::new("playerAction", END_TURN, FieldKind::Names(crate::steps::end_selecting::DISPATCH_NAMES), 0)
        .packed(BLOODLUST_SHIFT, 7),
    Field::bit("endPlayerAction", END_PLAYER_ACTION, 0),
    Field::new("blockDefenderId", END_PLAYER_ACTION, FieldKind::Player, 0).plus_one().packed(DEFENDER_SHIFT, 7),
    Field::flag("feedingAllowed", FEEDING_ALLOWED).plus_one(),
    Field::new("moveStack", MOVE_STACK, FieldKind::NonEmpty, 0),
    Field::flag("checkForgo", CHECK_FORGO),
    Field::new("dispatchPlayerAction", DISPATCH, FieldKind::Names(crate::steps::end_selecting::DISPATCH_NAMES), 0),
];
pub const UNSET: &[&str] = &["usingChainsaw", "thrownPlayerId"];

/// `dispatch_player_action`: 0 = none, else the `PlayerAction` discriminant + 1.
pub const DISPATCH: usize = 5;

fn end_turn(e: &Entry) -> bool {
    e.p[END_TURN] & F_END_TURN != 0
}

fn end_player_action(e: &Entry) -> bool {
    e.p[END_PLAYER_ACTION] & F_END_PLAYER_ACTION != 0
}

/// `block_defender_id`.
fn block_defender_of(e: &Entry) -> Slot {
    match (e.p[END_PLAYER_ACTION] & DEFENDER_MASK) >> DEFENDER_SHIFT {
        0 => NO_SLOT,
        w => (w - 1) as Slot,
    }
}

fn set_end_turn(e: &mut Entry, on: bool) {
    e.p[END_TURN] = e.p[END_TURN] & !F_END_TURN | on as i16;
}

/// `bloodlust_action`.
pub fn bloodlust_of(e: &Entry) -> Option<PlayerAction> {
    let w = (e.p[END_TURN] & BLOODLUST_MASK) >> BLOODLUST_SHIFT;
    if w >= 1 && w as usize <= PlayerAction::COUNT {
        Some(PlayerAction::from_u8((w - 1) as u8))
    } else {
        None
    }
}

/// The action a word of [`DISPATCH`] names.
fn action_of_word(w: i16) -> Option<PlayerAction> {
    if w >= 1 && w as usize <= PlayerAction::COUNT {
        Some(PlayerAction::from_u8((w - 1) as u8))
    } else {
        None
    }
}

/// `do_dispatch_player_action` (StepInitMoving's answer to a command that dispatches, e.g. the
/// throw of a player that declared the MOVE form): the acting player's action becomes the
/// dispatched one and its sequence is pushed (the defender: the game's, as the block defender
/// is never held); without a sequence of its own `execute_step` runs.
fn dispatch<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(action) = action_of_word(e.p[DISPATCH]) else { return Flow::Unported };
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if slot != NO_SLOT {
        let jumping = pos.acting.flag(ap::JUMPING);
        crate::select::change_player_action_held(pos, &mut ctx.dice, slot, action, jumping);
    }
    // The block defender the step holds, else the game's.
    let held = block_defender_of(e);
    let defender = if held != NO_SLOT { held } else { ctx.pos.g.defender };
    match push_for_action(e, fx, action, defender) {
        Some(flow) => flow,
        None => execute_step(ctx, e, fx),
    }
}

/// `push_sequence_for_player_action(action, .., block_defender_id)`: `Some` when the action
/// has a sequence of its own (pushed), `None` when it has none. The step's chainsaw flag, block kinds and thrown player are
/// never set in the fast core (class a): false / none.
fn push_for_action(e: &Entry, fx: &mut Fx, action: PlayerAction, defender: Slot) -> Option<Flow> {
    match action {
        PlayerAction::ViciousVines | PlayerAction::Block => {
            seqs::block(fx, &seqs::BlockParams { block_defender: NO_SLOT });
        }
        PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::PutridRegurgitationMove | PlayerAction::KickEmBlitz => {
            seqs::blitz_block_with_kinds(fx, &seqs::BlitzBlockParams { block_defender: defender, publish_defender: false }, 0);
        }
        PlayerAction::Foul | PlayerAction::FoulMove => {
            seqs::foul(fx, &seqs::FoulParams { defender, using_chainsaw: false });
        }
        PlayerAction::HandOver
        | PlayerAction::HandOverMove
        | PlayerAction::Pass
        | PlayerAction::PassMove
        | PlayerAction::HailMaryPass => {
            seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE });
        }
        PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove => {
            seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player: NO_SLOT, is_kicked: false });
        }
        PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove => {
            seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player: NO_SLOT, is_kicked: true });
        }
        PlayerAction::Gaze => {
            seqs::move_(
                fx,
                &MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: bloodlust_of(e) },
            );
        }
        PlayerAction::Punt => seqs::punt(fx),
        _ => return None,
    }
    Some(Flow::Next)
}

/// `UtilPlayer::can_hand_over`: the player stands on the ball (the ball not moving; in play
/// or not) and a team-mate with tackle zones stands next to him.
fn can_hand_over(pos: &Position, slot: Slot) -> bool {
    let at = pos.board.coord(slot);
    !at.is_none() && pos.g.ball == at && !pos.g.ball_moving && adjacent_with_tacklezones(pos, is_home_slot(slot), at) > 0
}

/// `UtilPlayer::can_foul`: a prone or stunned opponent stands next to the player.
fn can_foul(pos: &Position, slot: Slot) -> bool {
    let at = pos.board.coord(slot);
    !at.is_none()
        && at.neighbours().iter().any(|&c| {
            c.is_on_pitch() && {
                let s = pos.board.player_at(c);
                s != NO_SLOT
                    && is_home_slot(s) != is_home_slot(slot)
                    && pos.board.state(s).is_some_and(|st| st.is_prone_or_stunned())
            }
        })
}

/// `can_kick_team_mate(game, kicker, false)` / `can_throw_team_mate(game, thrower, false)` of
/// StepEndMoving (bb2025 `TtmMechanic`): the kicker can kick team-mates (the thrower: is not
/// prone and can throw team-mates; no strength test, TTM_NO_STRENGTH_REQUIREMENT being on), and
/// a player of the active team on a square next to him (`neighbours`, off the pitch too) can be
/// thrown and is not pinned. A prone thrower can throw only under
/// `allowSpecialActionsFromProne` (`TtmMechanic::can_throw`).
fn can_ttm(pos: &Position, slot: Slot, kick: bool) -> bool {
    let p = &pos.players[slot as usize];
    if kick {
        if !p.has_prop(prop::CAN_KICK_TEAM_MATES) {
            return false;
        }
    } else {
        let from_prone = pos.g.options & opt::ALLOW_SPECIAL_ACTIONS_FROM_PRONE != 0;
        if pos.board.state(slot).is_some_and(|st| st.is_prone()) && !from_prone {
            return false;
        }
        if !p.has_prop(prop::CAN_THROW_TEAM_MATES) {
            return false;
        }
    }
    let at = pos.board.coord(slot);
    if at.is_none() {
        return false;
    }
    let mut found = false;
    for c in at.neighbours() {
        let s = pos.board.player_at(c);
        if s == NO_SLOT {
            continue;
        }
        let m = &pos.players[s as usize];
        let throwable = m.has_prop(prop::CAN_BE_THROWN)
            || (m.has_prop(prop::CAN_BE_THROWN_IF_STRENGTH_IS3OR_LESS) && m.stats[crate::state::stat::ST] <= 3);
        if throwable && !pos.board.state(s).is_some_and(|st| st.is_pinned()) && pos.is_active_team(s) {
            found = true;
        }
    }
    found
}

/// `move_start` as nine bits: 0 = none, the square index + 1 (1..=390), [`START_UNHELD`] for
/// a coordinate that is no pitch square. The low eight bits are `Entry::phase`, the ninth is
/// `stack::F_STEP` of `Entry::flags` ([`hold_start`], [`held_start`]).
pub fn start_word(c: Coord) -> u16 {
    if !c.is_on_pitch() {
        return if c.is_none() { 0 } else { START_UNHELD };
    }
    c.index() as u16 + 1
}

fn hold_start(e: &mut Entry, w: u16) {
    e.phase = w as u8;
    if w > 0xff {
        e.flags |= crate::stack::F_STEP;
    } else {
        e.flags &= !crate::stack::F_STEP;
    }
}

/// The [`start_word`] the entry holds.
pub fn held_start(e: &Entry) -> u16 {
    e.phase as u16 | if e.flags & crate::stack::F_STEP != 0 { 0x100 } else { 0 }
}

/// `util_server_steps::check_touchdown`.
fn check_touchdown(pos: &Position) -> bool {
    if !pos.g.ball_in_play || pos.g.ball_moving || !pos.g.ball.is_on_pitch() {
        return false;
    }
    let carrier = pos.board.player_at(pos.g.ball);
    if carrier == NO_SLOT {
        return false;
    }
    let Some(state) = pos.board.state(carrier) else { return false };
    if state.is_prone_or_stunned() {
        return false;
    }
    // ENDZONE_AWAY is x 25, ENDZONE_HOME x 0.
    if is_home_slot(carrier) {
        pos.g.ball.x == 25
    } else {
        pos.g.ball.x == 0
    }
}

fn end_action(e: &Entry, fx: &mut Fx) -> Flow {
    seqs::end_player_action(
        fx,
        &EndPlayerActionParams {
            // `feeding_allowed.unwrap_or(true)`
            feeding_allowed: e.p[FEEDING_ALLOWED] != 1,
            end_player_action: true,
            end_turn: end_turn(e),
            check_forgo: e.p[CHECK_FORGO] != 0,
        },
    );
    Flow::Next
}

/// `start`: the held dispatch, else `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[DISPATCH] != 0 {
        return dispatch(ctx, e, fx);
    }
    execute_step(ctx, e, fx)
}

/// `execute_step`.
fn execute_step<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    // END_MOVING_CLEARS_DEFENDER
    pos.g.defender = NO_SLOT;
    let slot = pos.acting.slot;
    let action = pos.acting.action;
    let bloodlust = bloodlust_of(e);
    let tries_to_secure_ball = action == Some(PlayerAction::SecureTheBall)
        && !(pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && bloodlust == Some(PlayerAction::Move));
    let carries = slot != NO_SLOT && has_ball(pos, slot);
    let secure_the_ball_failed = end_player_action(e) && tries_to_secure_ball && !carries;
    // `ReportPlayerEvent(acting, "could not secure the ball, causing a turnover")`.
    if D::RECORDS && secure_the_ball_failed {
        use crate::report::{player_event, Rep};
        ctx.dice.report(Rep::PlayerEvent { slot, code: player_event::SECURE_THE_BALL_FAILED, skill: 0 });
    }
    if check_touchdown(pos) || secure_the_ball_failed {
        set_end_turn(e, true);
    }
    // Branch 1.
    if end_turn(e) || end_player_action(e) {
        return end_action(e, fx);
    }
    // Branch 2: a block defender (the Ball and Chain player's move into a player) is blocked.
    let defender = block_defender_of(e);
    if defender != NO_SLOT {
        // `ask_for_block_kind`: under `allowSpecialBlocksWithBallAndChain`, a player with a block
        // alternative against a defender neither prone nor stunned; the defender is set then.
        let special = pos.g.options & opt::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN != 0;
        let alternative = slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::PROVIDES_BLOCK_ALTERNATIVE);
        let params = seqs::BlockParams { block_defender: defender };
        if special && alternative && pos.board.state(defender).is_some_and(|st| !st.is_prone_or_stunned()) {
            pos.g.defender = defender;
            seqs::block_asking_kind(fx, &params);
        } else {
            seqs::block(fx, &params);
        }
        return Flow::Next;
    }
    // Branch 3: a non-moving action pushes its own sequence (with the game's defender, which
    // was just cleared: none), if it has one.
    if slot != NO_SLOT {
        if let Some(a) = action {
            let pass_without_ball = (a == PlayerAction::Pass || a == PlayerAction::HandOver) && !carries;
            if !is_moving(a) && !pass_without_ball {
                if let Some(flow) = push_for_action(e, fx, a, NO_SLOT) {
                    return flow;
                }
            }
        }
    }
    let pos = &mut ctx.pos;
    // Branch 4: the rest of the path; the BlitzMove sequence for BLITZ_MOVE alone.
    // (m37 r5, class a) MOVE_STACK is published with the path's length by the selection and
    // InitMoving, from the path the fast core holds (`Ctx::path`; the bridge loads it from the
    // engine's `moveStack`), so a held move stack has a path; MOVE_START is the mover's square
    // at the selection or at InitMoving, a pitch square (a player in a box does not move).
    // Either otherwise is a debug assertion: no path goes on as without a move stack, a start
    // off the pitch as none.
    #[cfg(not(test))]
    debug_assert!(e.p[MOVE_STACK] == 0 || (!ctx.path.is_empty() && held_start(e) != START_UNHELD), "EndMoving: a move stack without a path or a pitch start");
    if e.p[MOVE_STACK] != 0 && !ctx.path.is_empty() {
        let held = held_start(e);
        let move_start = if held == 0 || held == START_UNHELD { Coord::NONE } else { Coord::from_index(held as usize - 1) };
        if action == Some(PlayerAction::BlitzMove) {
            seqs::blitz_move(fx, &BlitzMoveParams { move_stack_len: ctx.path.len(), gaze_victim: NO_SLOT, move_start });
            return Flow::Next;
        }
        seqs::move_(fx, &MoveParams { move_stack_len: ctx.path.len(), gaze_victim: NO_SLOT, move_start, bloodlust_action: bloodlust });
        return Flow::Next;
    }
    // Branch 5. `is_blitz_move`: BLITZ_MOVE, PUTRID_REGURGITATION_MOVE, KICK_EM_BLITZ.
    let blitz_move = matches!(
        action,
        Some(PlayerAction::BlitzMove) | Some(PlayerAction::PutridRegurgitationMove) | Some(PlayerAction::KickEmBlitz)
    );
    // `adjacent_target`: the selected player of the target selection stands next to the
    // acting player.
    let adjacent_target = slot != NO_SLOT
        && pos.target.is_some_and(|t| {
            t.selected != NO_SLOT && {
                let (at, own) = (pos.board.coord(t.selected), pos.board.coord(slot));
                at.is_some() && own.is_some() && at.is_adjacent(own)
            }
        });
    let can_make_next_move = if is_next_move_possible(pos, false) {
        true
    } else if slot == NO_SLOT {
        // (Every test of a player answers false for none.)
        matches!(action, Some(PlayerAction::PassMove) | Some(PlayerAction::PuntMove)) && carries
    } else {
        let ttm = match action {
            Some(PlayerAction::KickTeamMateMove) => Some(true),
            Some(PlayerAction::ThrowTeamMateMove) => Some(false),
            _ => None,
        };
        let own_test = match (action, ttm) {
            (_, Some(kick)) => can_ttm(pos, slot, kick),
            (Some(PlayerAction::HandOverMove), _) => can_hand_over(pos, slot),
            (Some(PlayerAction::PassMove), _) | (Some(PlayerAction::PuntMove), _) => carries,
            (Some(PlayerAction::FoulMove), _) => can_foul(pos, slot),
            (Some(PlayerAction::GazeMove), _) => find_tacklezones(pos, slot) > 0,
            _ => false,
        };
        own_test || (blitz_move && adjacent_target)
    };
    if can_make_next_move {
        let jumping = pos.acting.flag(ap::JUMPING);
        // (m37) `update_move_squares` refuses nothing.
        let _ = update_move_squares(pos, jumping);
        if blitz_move {
            // `update_dice_decorations` is display.
            seqs::blitz_move(fx, &BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE });
            return Flow::Next;
        }
        seqs::move_(fx, &MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: bloodlust });
        return Flow::Next;
    }
    // Branch 6.
    end_action(e, fx)
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let v = p.v as i16;
    match p.key {
        ParamKey::EndTurn => set_end_turn(e, v != 0),
        ParamKey::EndPlayerAction => {
            e.p[END_PLAYER_ACTION] = e.p[END_PLAYER_ACTION] & !F_END_PLAYER_ACTION | (v != 0) as i16
        }
        ParamKey::CheckForgo => e.p[CHECK_FORGO] = (v != 0) as i16,
        ParamKey::FeedingAllowed => e.p[FEEDING_ALLOWED] = 1 + (v != 0) as i16,
        ParamKey::MoveStack => e.p[MOVE_STACK] = (v > 0) as i16,
        ParamKey::MoveStart => hold_start(e, start_word(Coord::unpack(v))),
        ParamKey::BloodLustAction => {
            let w = if v == NONE {
                0
            } else if v >= 0 && (v as usize) < PlayerAction::COUNT {
                v + 1
            } else {
                return Recv::Unknown;
            };
            e.p[END_TURN] = e.p[END_TURN] & !BLOODLUST_MASK | w << BLOODLUST_SHIFT;
        }
        ParamKey::DispatchPlayerAction => {
            if v == NONE {
                e.p[DISPATCH] = 0;
            } else if v >= 0 && (v as usize) < PlayerAction::COUNT {
                e.p[DISPATCH] = v + 1;
            } else {
                return Recv::Unknown;
            }
        }
        // (m37 round 4, class a) A thrown player never reaches EndMoving in the fast core: its
        // one bb2025 publisher is InitMoving's CLIENT_THROW_TEAM_MATE / CLIENT_KICK_TEAM_MATE
        // arm, which the fast InitMoving does not have (the command is refused at the decision);
        // the other publishers (InitSelecting for EndSelecting, InitThrowTeamMate,
        // InitScatterPlayer, Swoop, PlaceCarriedPlayer, RaidingParty) run in sequences pushed
        // after the EndMoving of the action was popped, or at the head of EndPlayerAction. A
        // debug assertion (off in the unit tests); the player is ignored.
        ParamKey::ThrownPlayerId => {
            #[cfg(not(test))]
            debug_assert!(v == NO_PLAYER, "EndMoving: THROWN_PLAYER_ID {v}");
        }
        // The engine stores `Some(id)` whatever the id; a value that is no slot is not held.
        ParamKey::BlockDefenderId => {
            if v < 0 || v as usize >= crate::board::SLOTS {
                return Recv::Unknown;
            }
            e.p[END_PLAYER_ACTION] = e.p[END_PLAYER_ACTION] & !DEFENDER_MASK | (v + 1) << DEFENDER_SHIFT;
        }
        // (m37 round 4, class a) USING_CHAINSAW and the four block kinds reach EndMoving true only
        // from InitMoving's CLIENT_BLOCK / CLIENT_FOUL with a block kind or the chainsaw
        // (`Action::BlockKind`, `Action::FoulWithChainsaw`, the GUI's commands), which neither
        // agent sends and the fast core has no action for; the fast InitMoving publishes
        // USING_CHAINSAW false. The steps that publish them true (InitBlocking, InitFouling,
        // FoulChainsaw, PileDriver, FirstMoveFuriousOutburst) run in Block, Foul, Pile Driver and
        // Furious Outburst sequences, which hold no EndMoving and are pushed after the action's
        // EndMoving was popped. A debug assertion (off in the unit tests); the flag is ignored.
        ParamKey::UsingChainsaw => {
            #[cfg(not(test))]
            debug_assert!(v == 0, "EndMoving: USING_CHAINSAW true");
        }
        // Stored by the engine, not consumed.
        ParamKey::UsingStab | ParamKey::UsingVomit | ParamKey::UsingBreatheFire | ParamKey::UsingChomp => {
            #[cfg(not(test))]
            debug_assert!(v == 0, "EndMoving: a block kind true");
            return Recv::Pass;
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, SkillId, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::stat;

    fn ctx() -> Box<Ctx<SeededDice>> {
        Box::new(Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY })
    }

    fn mover(c: &mut Ctx<SeededDice>, at: Coord, ma: i8, current_move: i16) {
        c.pos.board.set_coord(3, at);
        c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        c.pos.players[3].stats[stat::MA] = ma;
        c.pos.acting.slot = 3;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.current_move = current_move;
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx.pushed().to_vec())
    }

    #[test]
    fn end_player_action_pushes_the_end_sequence_and_clears_the_defender() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.g.defender = 40;
        let mut e = Entry::labelled(StepId::EndMoving, Label::END_MOVING);
        e.p[END_PLAYER_ACTION] = 1;
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
        assert_eq!(pushed.last().unwrap().step, StepId::EndFeeding);
    }

    #[test]
    fn a_held_path_pushes_the_next_move_sequence() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
        let mut e = Entry::new(StepId::EndMoving);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 }), Recv::Consumed);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(4, 5).pack() as i32 }), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(pushed.last().unwrap().step, StepId::EndMoving);
    }

    /// (m37 r5, class a) A move start off the pitch, and a move stack without a path, cannot
    /// come (debug assertions, off in the unit tests): the start is taken as none, and no path
    /// goes on as without a move stack.
    #[test]
    fn a_move_start_off_the_pitch_or_no_path_falls_back() {
        let mut c = ctx();
        mover(&mut c, Coord::new(20, 5), 6, 1);
        c.path = Path::from_slice(&[Coord::new(21, 5)]).unwrap();
        let mut e = Entry::new(StepId::EndMoving);
        set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(26, 5).pack() as i32 });
        assert_eq!(held_start(&e), START_UNHELD);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::move_(&mut want, &MoveParams { move_stack_len: 1, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        assert_eq!(pushed, want.pushed().to_vec());
        // No path: as without a move stack.
        let mut without = e;
        without.p[MOVE_STACK] = 0;
        let mut c2 = ctx();
        mover(&mut c2, Coord::new(20, 5), 6, 1);
        let want = run(&mut c2, &mut without);
        let mut c = ctx();
        mover(&mut c, Coord::new(20, 5), 6, 1);
        assert_eq!(run(&mut c, &mut e), want);
    }

    /// Every pitch square is held (the ninth bit is `stack::F_STEP`, which leaves the machine's
    /// flags alone), and the rest of the path goes on from it.
    #[test]
    fn the_move_start_round_trips_through_the_phase() {
        use crate::machine::F_SELF_ON_STACK;
        use crate::stack::{F_RE_PUSHED, F_STALE, F_STEP};
        assert_eq!(F_STEP & (F_RE_PUSHED | F_STALE | F_SELF_ON_STACK), 0);
        for i in 0..390 {
            let c = Coord::from_index(i);
            let mut e = Entry::new(StepId::EndMoving);
            e.flags = F_RE_PUSHED | F_SELF_ON_STACK;
            set_param(&mut e, &Param { key: ParamKey::MoveStart, v: c.pack() as i32 });
            let w = held_start(&e);
            assert!(w != 0 && w != START_UNHELD);
            assert_eq!(Coord::from_index(w as usize - 1), c);
            assert_eq!(e.flags & !F_STEP, F_RE_PUSHED | F_SELF_ON_STACK);
            set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::NONE.pack() as i32 });
            assert_eq!((held_start(&e), e.flags), (0, F_RE_PUSHED | F_SELF_ON_STACK));
        }
        assert_eq!(start_word(Coord::NONE), 0);
        // A square the byte alone could not hold.
        let mut c = ctx();
        mover(&mut c, Coord::new(20, 5), 6, 1);
        c.path = Path::from_slice(&[Coord::new(21, 5)]).unwrap();
        let mut e = Entry::new(StepId::EndMoving);
        set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::MoveStart, v: Coord::new(19, 5).pack() as i32 });
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::move_(
            &mut want,
            &MoveParams { move_stack_len: 1, gaze_victim: NO_SLOT, move_start: Coord::new(19, 5), bloodlust_action: None },
        );
        assert_eq!(pushed, want.pushed().to_vec());
    }

    #[test]
    fn move_left_pushes_a_move_sequence_and_updates_the_move_squares() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.move_squares.as_slice().len(), 8);
    }

    #[test]
    fn no_move_left_ends_the_action() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 6);
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
        assert_eq!(e.p[END_TURN], 0);
    }

    #[test]
    fn a_touchdown_sets_end_turn() {
        let mut c = ctx();
        mover(&mut c, Coord::new(25, 5), 6, 1);
        c.pos.g.ball = Coord::new(25, 5);
        c.pos.g.ball_in_play = true;
        let mut e = Entry::new(StepId::EndMoving);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e.p[END_TURN], 1);
        assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
    }

    #[test]
    fn no_touchdown_for_a_prone_carrier_or_a_moving_ball() {
        let mut c = ctx();
        mover(&mut c, Coord::new(25, 5), 6, 1);
        c.pos.g.ball = Coord::new(25, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        assert!(!check_touchdown(&c.pos));
        c.pos.g.ball_moving = false;
        assert!(check_touchdown(&c.pos));
        c.pos.board.set_state(3, PState(PRONE | BIT_ACTIVE));
        assert!(!check_touchdown(&c.pos));
        // An away carrier scores at x 0, not at x 25.
        c.pos.board.set_coord(40, Coord::new(25, 6));
        c.pos.board.set_state(40, PState(STANDING));
        c.pos.g.ball = Coord::new(25, 6);
        assert!(!check_touchdown(&c.pos));
    }

    #[test]
    fn a_failed_secure_the_ball_ends_the_turn() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::SecureTheBall);
        let mut e = Entry::new(StepId::EndMoving);
        e.p[END_PLAYER_ACTION] = 1;
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(e.p[END_TURN], 1);
    }

    /// `is_blitz_move`: KICK_EM_BLITZ and PUTRID_REGURGITATION_MOVE go on with the BlitzMove
    /// sequence in branch 5, and with the Move sequence in branch 4 (BLITZ_MOVE alone there).
    #[test]
    fn the_other_blitz_kinds_go_on_as_the_engine_does() {
        for action in [PlayerAction::KickEmBlitz, PlayerAction::PutridRegurgitationMove] {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 1);
            c.pos.acting.action = Some(action);
            let (flow, pushed) = run(&mut c, &mut Entry::new(StepId::EndMoving));
            assert_eq!(flow, Flow::Next);
            let mut want = Box::new(Fx::new());
            seqs::blitz_move(&mut want, &seqs::BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE });
            assert_eq!(pushed, want.pushed().to_vec());
            c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
            let mut e = Entry::new(StepId::EndMoving);
            set_param(&mut e, &Param { key: ParamKey::MoveStack, v: 1 });
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            let mut want = Box::new(Fx::new());
            let m = MoveParams { move_stack_len: 1, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None };
            seqs::move_(&mut want, &m);
            assert_eq!(pushed, want.pushed().to_vec());
        }
    }

    /// A BLITZ_MOVE with a move left goes on with the BlitzMove sequence.
    #[test]
    fn a_blitz_move_goes_on_with_the_blitz_move_sequence() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        let (flow, pushed) = run(&mut c, &mut Entry::new(StepId::EndMoving));
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::blitz_move(&mut want, &seqs::BlitzMoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE });
        assert_eq!(pushed, want.pushed().to_vec());
    }

    /// `set_parameter_feeding_allowed_accepted`, `feeding_allowed_defaults_to_true_when_not_set`:
    /// the EndPlayerAction sequence gets the value, true when none was given.
    #[test]
    fn feeding_allowed_goes_into_the_end_of_the_action() {
        for (given, feeding_allowed) in [(None, true), (Some(1), true), (Some(0), false)] {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 6);
            let mut e = Entry::new(StepId::EndMoving);
            if let Some(v) = given {
                assert_eq!(set_param(&mut e, &Param { key: ParamKey::FeedingAllowed, v }), Recv::Consumed);
            }
            assert_eq!(e.p[FEEDING_ALLOWED], given.map_or(0, |v| v as i16 + 1));
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            let mut want = Box::new(Fx::new());
            seqs::end_player_action(
                &mut want,
                &EndPlayerActionParams { feeding_allowed, end_player_action: true, end_turn: false, check_forgo: false },
            );
            assert_eq!(pushed, want.pushed().to_vec());
        }
    }

    /// `handle_command_pass_dispatches_player_action` / `..hand_off..` (here through `start`,
    /// as StepInitMoving's dispatch arrives): the acting player's action becomes the dispatched
    /// one and the Pass sequence is pushed without a target; no touchdown or end-of-action test
    /// runs. The other dispatches push their own sequence, or run `execute_step`.
    /// engine: step_end_moving.rs::set_parameter_dispatch_player_action_accepted (every action
    /// is stored, BLOCK included)
    #[test]
    fn a_dispatched_pass_or_hand_over_pushes_the_pass_sequence() {
        for (declared, dispatched) in
            [(PlayerAction::PassMove, PlayerAction::Pass), (PlayerAction::HandOverMove, PlayerAction::HandOver)]
        {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 1);
            c.pos.acting.action = Some(declared);
            c.pos.g.defender = 40;
            let mut e = Entry::new(StepId::EndMoving);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::DispatchPlayerAction, v: dispatched as i32 }), Recv::Consumed);
            assert_eq!(e.p[DISPATCH], dispatched as i16 + 1);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            assert_eq!(c.pos.acting.action, Some(dispatched));
            assert_eq!(c.pos.g.defender, 40);
            let mut want = Box::new(Fx::new());
            seqs::pass(&mut want, &seqs::PassParams { target_coordinate: Coord::NONE });
            assert_eq!(pushed, want.pushed().to_vec());
            assert_eq!(c.dice.calls, 0);
        }
        // A dispatched blitz: the BlitzBlock sequence against the game's defender.
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        c.pos.g.defender = 40;
        let mut e = Entry::new(StepId::EndMoving);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DispatchPlayerAction, v: PlayerAction::Blitz as i32 }), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Blitz));
        let mut want = Box::new(Fx::new());
        seqs::blitz_block_with_kinds(&mut want, &seqs::BlitzBlockParams { block_defender: 40, publish_defender: false }, 0);
        assert_eq!(pushed, want.pushed().to_vec());
        // `the_blitz_block_takes_the_command_defender_over_a_stale_game_defender`: the held
        // block defender wins over the game's.
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        c.pos.g.defender = 40;
        let mut e = Entry::new(StepId::EndMoving);
        set_param(&mut e, &Param { key: ParamKey::DispatchPlayerAction, v: PlayerAction::Blitz as i32 });
        set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: 41 });
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::blitz_block_with_kinds(&mut want, &seqs::BlitzBlockParams { block_defender: 41, publish_defender: false }, 0);
        assert_eq!(pushed, want.pushed().to_vec());
        // `handle_command_block_dispatches_player_action`,
        // `handle_command_foul_dispatches_player_action`,
        // `foul_command_passes_its_target_to_init_fouling`: the Block sequence (without a
        // defender, as the engine builds it) and the Foul sequence with the held target.
        for (dispatched, build) in [
            (PlayerAction::Block, (|fx| seqs::block(fx, &seqs::BlockParams { block_defender: NO_SLOT })) as fn(&mut Fx)),
            (PlayerAction::Foul, |fx| seqs::foul(fx, &seqs::FoulParams { defender: 41, using_chainsaw: false })),
        ] {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 1);
            let mut e = Entry::new(StepId::EndMoving);
            set_param(&mut e, &Param { key: ParamKey::DispatchPlayerAction, v: dispatched as i32 });
            set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: 41 });
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!((flow, c.pos.acting.action), (Flow::Next, Some(dispatched)));
            let mut want = Box::new(Fx::new());
            build(&mut want);
            assert_eq!(pushed, want.pushed().to_vec());
        }
        // A dispatched action without a sequence of its own: `execute_step`.
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 6);
        let mut e = Entry::new(StepId::EndMoving);
        e.p[DISPATCH] = PlayerAction::Move as i16 + 1;
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!((flow, pushed[0].step), (Flow::Next, StepId::PlaceCarriedPlayer));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DispatchPlayerAction, v: NONE as i32 }), Recv::Consumed);
        assert_eq!(e.p[DISPATCH], 0);
    }

    /// `block_action_when_not_moving_pushes_block_sequence`,
    /// `foul_action_when_not_moving_pushes_foul_sequence`,
    /// `pass_action_when_not_moving_pushes_pass_sequence` and the GAZE arm of
    /// `push_sequence_for_player_action`: a non-moving action pushes its own sequence (the
    /// defender: none, the game's was just cleared); GAZE the Move sequence with the Blood Lust
    /// action; `punt_action_when_not_moving_pushes_punt_sequence`: PUNT the Punt sequence.
    #[test]
    fn a_non_moving_action_pushes_its_own_sequence() {
        let cases: [(PlayerAction, fn(&mut Fx)); 6] = [
            (PlayerAction::Punt, seqs::punt),
            (PlayerAction::Block, |fx| seqs::block(fx, &seqs::BlockParams { block_defender: NO_SLOT })),
            (PlayerAction::Pass, |fx| seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE })),
            (PlayerAction::Foul, |fx| seqs::foul(fx, &seqs::FoulParams { defender: NO_SLOT, using_chainsaw: false })),
            (PlayerAction::ThrowTeamMate, |fx| {
                seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player: NO_SLOT, is_kicked: false })
            }),
            (PlayerAction::Gaze, |fx| {
                seqs::move_(
                    fx,
                    &MoveParams {
                        move_stack_len: 0,
                        gaze_victim: NO_SLOT,
                        move_start: Coord::NONE,
                        bloodlust_action: Some(PlayerAction::Move),
                    },
                )
            }),
        ];
        for (action, build) in cases {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 1);
            c.pos.acting.action = Some(action);
            c.pos.g.defender = 40;
            // The passer holds the ball (a PASS without it is a moving one).
            c.pos.g.ball = Coord::new(5, 5);
            c.pos.g.ball_in_play = true;
            let mut e = Entry::new(StepId::EndMoving);
            set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 });
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "{action:?}");
            let mut want = Box::new(Fx::new());
            build(&mut want);
            assert_eq!(pushed, want.pushed().to_vec(), "{action:?}");
        }
    }

    /// `block_defender_id_pushes_block_sequence`, `set_parameter_block_defender_id_accepted`,
    /// `block_defender_without_option_does_not_set_defender_id`,
    /// `block_defender_with_option_enabled_but_player_lacks_alt_skill_does_not_set_defender_id`:
    /// a held block defender gets the Block sequence against him (no block kind asked, the
    /// game's defender left alone). With `allowSpecialBlocksWithBallAndChain` a block
    /// alternative against a defender neither prone nor stunned asks for the block kind and
    /// sets the defender (read off `execute_step` branch 2; no engine test has the skill).
    #[test]
    fn a_block_defender_is_blocked() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        c.pos.board.set_coord(40, Coord::new(6, 5));
        c.pos.board.set_state(40, PState(STANDING));
        let mut e = Entry::new(StepId::EndMoving);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: 40 }), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut want = Box::new(Fx::new());
        seqs::block(&mut want, &seqs::BlockParams { block_defender: 40 });
        assert_eq!(pushed, want.pushed().to_vec());
        // With a block alternative (Stab): the plain block without the option.
        let mut skills = *c.pos.players[3].skills();
        skills.insert(SkillId::Stab);
        c.pos.players[3].set_skills(skills);
        assert_eq!(run(&mut c, &mut e), (Flow::Next, pushed.clone()));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        c.pos.g.options |= opt::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN;
        let mut want = Box::new(Fx::new());
        seqs::block_asking_kind(&mut want, &seqs::BlockParams { block_defender: 40 });
        assert_eq!(run(&mut c, &mut e), (Flow::Next, want.pushed().to_vec()));
        assert_eq!(c.pos.g.defender, 40);
        c.pos.board.set_state(40, PState(PRONE));
        assert_eq!(run(&mut c, &mut e), (Flow::Next, pushed.clone()));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        // The end of the action comes first.
        set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        assert_eq!(block_defender_of(&e), 40);
        assert_eq!(run(&mut c, &mut e).1[0].step, StepId::PlaceCarriedPlayer);
    }

    /// The Blood Lust action rides on the next Move sequence, and a MOVE one under Blood Lust
    /// is no try to secure the ball (`tries_to_secure_ball`).
    #[test]
    fn the_blood_lust_action_goes_into_the_next_move_sequence() {
        let mut c = ctx();
        mover(&mut c, Coord::new(5, 5), 6, 1);
        let mut e = Entry::new(StepId::EndMoving);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 }), Recv::Consumed);
        assert_eq!(bloodlust_of(&e), Some(PlayerAction::Move));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 0 }), Recv::Consumed);
        assert_eq!(bloodlust_of(&e), Some(PlayerAction::Move));
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        let m = MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: Some(PlayerAction::Move) };
        seqs::move_(&mut want, &m);
        assert_eq!(pushed, want.pushed().to_vec());
        // Secure the Ball without the ball: a turnover, unless the Blood Lust action is MOVE.
        for (suffering, turnover) in [(false, true), (true, false)] {
            let mut c = ctx();
            mover(&mut c, Coord::new(5, 5), 6, 1);
            c.pos.acting.action = Some(PlayerAction::SecureTheBall);
            c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, suffering);
            let mut e = Entry::new(StepId::EndMoving);
            set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: PlayerAction::Move as i32 });
            set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
            run(&mut c, &mut e);
            assert_eq!(end_turn(&e), turnover);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BloodLustAction, v: NONE as i32 }), Recv::Consumed);
        assert_eq!(bloodlust_of(&e), None);
    }

    /// `hand_over_move_with_can_hand_over_pushes_move_sequence`,
    /// `hand_over_move_without_can_hand_over_falls_through_to_end_player_action`,
    /// `kick_team_mate_move_ignores_blitz_used_flag`, and the foul, gaze and throw tests of
    /// branch 5: with no move left, the action's own test decides whether the next Move
    /// sequence comes.
    #[test]
    fn with_no_move_left_the_action_s_own_test_decides() {
        let at = Coord::new(5, 5);
        let next_to = Coord::new(6, 5);
        let go_on = |action: PlayerAction, setup: &dyn Fn(&mut Ctx<SeededDice>)| {
            let mut c = ctx();
            mover(&mut c, at, 6, 6);
            c.pos.g.home_playing = true;
            c.pos.acting.action = Some(action);
            setup(&mut c);
            let (flow, pushed) = run(&mut c, &mut Entry::new(StepId::EndMoving));
            assert_eq!(flow, Flow::Next);
            pushed[0].step == StepId::InitMoving
        };
        // Hand over: on the ball, a team-mate with tackle zones next to him.
        let mate = |c: &mut Ctx<SeededDice>| {
            c.pos.board.set_coord(4, next_to);
            c.pos.board.set_state(4, PState(STANDING | BIT_ACTIVE));
        };
        assert!(!go_on(PlayerAction::HandOverMove, &mate));
        assert!(go_on(PlayerAction::HandOverMove, &|c| {
            mate(c);
            c.pos.g.ball = at;
            c.pos.g.ball_in_play = true;
        }));
        // Foul: a prone opponent next to him.
        let opponent = |c: &mut Ctx<SeededDice>, st: u32| {
            c.pos.board.set_coord(40, next_to);
            c.pos.board.set_state(40, PState(st));
        };
        assert!(!go_on(PlayerAction::FoulMove, &|c| opponent(c, STANDING)));
        assert!(go_on(PlayerAction::FoulMove, &|c| opponent(c, PRONE)));
        // Gaze: an opponent with tackle zones next to him.
        assert!(!go_on(PlayerAction::GazeMove, &|c| opponent(c, PRONE)));
        assert!(go_on(PlayerAction::GazeMove, &|c| opponent(c, STANDING | BIT_ACTIVE)));
        // Kick team-mate: the kicker kicks, a throwable team-mate of the active team next to him.
        let give_skill = |c: &mut Ctx<SeededDice>, slot: usize, s: SkillId| {
            let mut skills = *c.pos.players[slot].skills();
            skills.insert(s);
            c.pos.players[slot].set_skills(skills);
        };
        let kickable = |c: &mut Ctx<SeededDice>| {
            mate(c);
            c.pos.set_blitz_used(true);
            give_skill(c, 3, SkillId::KickTeamMate);
            give_skill(c, 4, SkillId::RightStuff);
        };
        assert!(!go_on(PlayerAction::KickTeamMateMove, &mate));
        assert!(go_on(PlayerAction::KickTeamMateMove, &kickable));
        assert!(!go_on(PlayerAction::ThrowTeamMateMove, &kickable));
        // Throw team-mate (bb2025 `TtmMechanic::can_throw`): a prone thrower only under
        // `allowSpecialActionsFromProne`.
        let throwable = |c: &mut Ctx<SeededDice>, prone: bool, option: bool| {
            mate(c);
            give_skill(c, 3, SkillId::ThrowTeamMate);
            give_skill(c, 4, SkillId::RightStuff);
            if prone {
                c.pos.board.set_state(3, PState(PRONE | BIT_ACTIVE));
            }
            if option {
                c.pos.g.options |= opt::ALLOW_SPECIAL_ACTIONS_FROM_PRONE;
            }
        };
        assert!(go_on(PlayerAction::ThrowTeamMateMove, &|c| throwable(c, false, false)));
        assert!(!go_on(PlayerAction::ThrowTeamMateMove, &|c| throwable(c, true, false)));
        assert!(go_on(PlayerAction::ThrowTeamMateMove, &|c| throwable(c, true, true)));
    }

    #[test]
    fn parameters_are_consumed_as_the_engine_does() {
        let mut e = Entry::new(StepId::EndMoving);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::EndTurn, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::FeedingAllowed, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::FeedingAllowed, 0), Recv::Consumed);
        assert_eq!(give(ParamKey::UsingChainsaw, 0), Recv::Consumed);
        assert_eq!(give(ParamKey::UsingStab, 0), Recv::Pass);
        // (class a) The flags true and a thrown player, which cannot come, change nothing.
        assert_eq!(give(ParamKey::UsingStab, 1), Recv::Pass);
        assert_eq!(give(ParamKey::UsingChomp, 1), Recv::Pass);
        assert_eq!(give(ParamKey::UsingChainsaw, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::ThrownPlayerId, 3), Recv::Consumed);
        assert_eq!(give(ParamKey::BlockDefenderId, NO_PLAYER as i32), Recv::Unknown);
        assert_eq!(give(ParamKey::BlockDefenderId, 4), Recv::Consumed);
        assert_eq!(give(ParamKey::BloodLustAction, NONE as i32), Recv::Consumed);
        assert_eq!(give(ParamKey::BloodLustAction, PlayerAction::COUNT as i32), Recv::Unknown);
        assert_eq!(give(ParamKey::DispatchPlayerAction, PlayerAction::Blitz as i32), Recv::Consumed);
        assert_eq!(give(ParamKey::DispatchPlayerAction, PlayerAction::COUNT as i32), Recv::Unknown);
        assert_eq!(give(ParamKey::CoordinateFrom, 0), Recv::Pass);
        assert_eq!(e.p, [1, 1 | 5 << DEFENDER_SHIFT, 1, 0, 1, PlayerAction::Blitz as i16 + 1]);
        assert_eq!(block_defender_of(&e), 4);
    }
}
