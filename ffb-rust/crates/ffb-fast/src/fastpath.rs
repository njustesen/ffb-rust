//! Whole-command fast paths: a command in a *plain* position is answered in straight-line code,
//! without the step machine. The machine (`Machine::apply_generic`) stays the reference and the
//! fallback: a fast path either leaves machine and context exactly as the machine would have, or
//! changes nothing and answers `None`.
//!
//! The paths (free of dice but for one roll: a plain square of a mover whose Bone Head or Take
//! Root roll is still open rolls it, with dice that can be taken back, and leaves a failed roll
//! to the machine with the dice put back):
//!
//! - **a plain square** ([`plain_square`]): `Action::Move` with a path of one square, given to
//!   InitSelecting (the parked mover of a MOVE declaration) or to InitMoving (a mover between
//!   two squares). The machine runs the rest of the Select sequence, the Move sequence (46
//!   steps, of which InitMoving, InitActivation, Move, DivingTackle and EndMoving change the
//!   position) and then the next Move sequence up to its waiting InitMoving (after a step
//!   without a rush a further move is always possible).
//! - **the end of a plain mover's action** ([`plain_end`]): `Action::EndPlayerAction` given to
//!   InitMoving. The machine runs EndMoving, the EndPlayerAction sequence (15 steps) and the
//!   Select sequence up to its waiting InitSelecting.
//!
//! What makes a position plain is one conservative predicate per path; whatever it does not
//! name is left to the machine. The stack must be exactly the sequence the waiting step heads
//! (nothing below it, every payload as the generator built it), so no parameter a step
//! publishes on the way can reach an entry that outlives the command.
//!
//! Proof of equality: a build with debug assertions runs the machine on the kept state after
//! every fast path and holds the two to each other ([`shortcut`]); the test below does it on
//! random positions; `fast-bench --speed --verify-fastpath` does it in a release build over real
//! games (`ffb-fast-bridge` `speed.rs`).

use crate::board::{Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{GameStatus, PlayerAction, SkillId, StepId, TurnMode};
use crate::pstate::{BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET, MOVING, STANDING};
use crate::select::{has_ball, is_considered_stalling};
use crate::state::ind;
use crate::steps::end_turn;
use crate::reroll::skill_roll_successful;
use crate::state::stat;
use crate::steps::stand_up::MINIMUM_MOVE_TO_STAND_UP;
use crate::geom::{Coord, FIELD_WIDTH, SQUARES};
use crate::machine::{Fx, Halt, Machine};
use crate::moves::{find_tacklezones, is_next_move_going_for_it, is_next_move_possible};
use crate::props::prop;
use crate::pstate::PRONE;
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::{Entry, Stack};
use crate::state::{ap, opt, td, Position};
use crate::steps::end_feeding::{change_player_action_to_none, check_touchdown};
use std::sync::OnceLock;

/// The two decisions a fast path starts from and ends at, as the machine leaves them: the
/// waiting step and the stack under it (with the stack's runs, as a push of the sequence and a
/// pop of its first step leave them).
struct Waits {
    /// InitSelecting of a Select sequence (no persistence update, no blitz move) and the 18
    /// steps under it.
    select_cur: Entry,
    select_rest: Stack,
    /// InitMoving of a Move sequence without a path, gaze victim, start or Blood Lust action,
    /// and the 45 steps under it.
    move_cur: Entry,
    move_rest: Stack,
    /// The Select sequence a turn starts with (built with the persistence update) is, entry
    /// for entry, the one above: its InitSelecting and the 18 steps under it. (The parameter
    /// has no payload word.) [`plain_end_turn`] answers only while this holds.
    turn_start_is_select: bool,
}

static WAITS: OnceLock<Waits> = OnceLock::new();

/// The waiting first step of the sequence `generate` pushes, and the stack under it. A
/// generator that pushed nothing gives a NoOp, which no waiting step equals.
fn waiting(generate: impl Fn(&mut Fx)) -> (Entry, Stack) {
    let mut fx = Fx::new();
    generate(&mut fx);
    let mut stack = Stack::new();
    let mut current = Entry::new(StepId::NoOp);
    if let Some((seq, masks)) = fx.last_push() {
        let pushed = match masks {
            Some(masks) => stack.push_masked(seq, masks),
            None => stack.push_sequence(seq),
        };
        if pushed {
            if let Some(first) = stack.pop() {
                current = first;
            }
        }
    }
    (current, stack)
}

/// The marks of the two constant stacks (`Stack::mark`): a stack that carries one is a copy of
/// that constant with no entry changed since, so the comparison of its entries is known to
/// hold ([`is_constant`]). Only [`waits`] gives a mark; a stack gets one by being copied from
/// a constant (the end of a fast path), and loses it by any change and by every command the
/// machine runs (`Machine::apply_generic`). [`mark_holds`] is the check of that claim.
const MARK_SELECT: u8 = 1;
const MARK_MOVE: u8 = 2;

fn waits() -> &'static Waits {
    WAITS.get_or_init(|| {
        let (select_cur, mut select_rest) =
            waiting(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false }));
        let (move_cur, mut move_rest) = waiting(|fx| {
            seqs::move_(
                fx,
                &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None },
            )
        });
        let (turn_cur, turn_rest) =
            waiting(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let turn_start_is_select = turn_cur == select_cur && turn_rest.entries() == select_rest.entries();
        select_rest.set_mark(MARK_SELECT);
        move_rest.set_mark(MARK_MOVE);
        Waits { select_cur, select_rest, move_cur, move_rest, turn_start_is_select }
    })
}

/// The stack's entries are the constant's: by its mark, or else by comparing them.
#[inline]
fn is_constant(stack: &Stack, constant: &Stack) -> bool {
    stack.mark() == constant.mark() || stack.entries() == constant.entries()
}

/// Makes the stack the constant. A stack that carries the constant's mark is the constant
/// already (every field: it was copied from it and not changed since).
#[inline]
fn set_constant(stack: &mut Stack, constant: &Stack) {
    if stack.mark() != constant.mark() {
        stack.copy_from(constant);
    }
}

/// What a mark claims: a marked stack holds the entries of the constant with that mark. (A
/// mark no constant has claims nothing true.) For the checks: the debug dual-run, the test,
/// `fast-bench --verify-fastpath`.
pub fn mark_holds(m: &Machine<Action>) -> bool {
    let w = waits();
    match m.stack.mark() {
        0 => true,
        MARK_SELECT => m.stack.entries() == w.select_rest.entries(),
        MARK_MOVE => m.stack.entries() == w.move_rest.entries(),
        _ => false,
    }
}

/// Why a fast path left a command to the machine: the first test that failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Miss {
    /// A command no fast path takes.
    Command,
    /// The machine does not wait, or holds a forwarded command.
    NotWaiting,
    /// The waiting step is not the InitSelecting / InitMoving of the constants.
    WaitingStep,
    /// The stack under it is not the constant sequence.
    Stack,
    NoActingPlayer,
    /// The acting player's action is not MOVE.
    NotMoveAction,
    /// An acting-player flag outside [`PLAIN_FLAGS`].
    ActingFlags,
    TargetSelection,
    Defender,
    TurnMode,
    GameFinished,
    TimeoutEnforced,
    StallingMark,
    Wisdom,
    /// A mover with a negatrait roll the fast paths do not make.
    Negatrait,
    /// The Bone Head or Take Root roll of a plain square failed (the dice were put back).
    NegatraitFailed,
    /// A mover that stands up with a roll (too little movement).
    StandUpRoll,
    /// Moves randomly, rushes after a block, a once-only extra rush.
    SpecialMover,
    /// A path that is not exactly one square.
    PathLength,
    /// A square off the pitch, not adjacent, or (0, 0).
    Square,
    NoState,
    Pinned,
    NotAbleToMove,
    SquareOccupied,
    TrapDoors,
    NoMoveLeft,
    /// The step is a rush.
    Rush,
    /// The mover stands in an opposing tackle zone.
    Dodge,
    /// A moving ball on the target square.
    PickUp,
    /// A held ball in, or carried into, an end-zone column.
    BallInEndZone,
    Touchdown,
    /// An activation: not a MOVE declaration, or a slot out of range.
    NotMoveDeclaration,
    /// An activation while a player is acting.
    ActingPlayer,
    /// An activation of a player that cannot be selected.
    NotSelectable,
    /// An activation of a player with a property the stalling check does not port.
    UnportedProperty,
    /// The end of a turn that ends the half (both teams played their eight turns).
    NewHalf,
    /// The end of a turn with an inducement to offer in one of its windows.
    Inducement,
    /// The end of a turn with a player the turn change does not port or asks a coach about:
    /// the Wisdom enhancement, a player that misses the turn, one that stands team-mates up.
    TurnEndPlayer,
    /// The end of a turn with a player marked as a multiple-block target.
    BlockTargets,
    /// The end of a turn of a team whose ball carrier stalls (or cannot be judged).
    Staller,
    /// A dodge the fast paths do not make: a mover who ignores tackle zones or may change the
    /// roll afterwards, an opponent next to the square left who can act on the dodge
    /// (Tentacles, Shadowing, Diving Tackle, Prehensile Tail), a shared square.
    DodgeNeighbour,
    /// The dodge roll of a plain square failed (the dice were put back).
    DodgeFailed,
}

impl Miss {
    pub const COUNT: usize = Miss::DodgeFailed as usize + 1;
}

/// The dodge of a plain square, when the fast path makes it: what the roll needs (`StepMoveDodge`
/// `dodge_1121` without Diving Tackle: `max(2, AG + modifiers)`). The machine runs, besides
/// the steps of a square without a dodge: Tentacles (nobody next to the square left has it),
/// MoveDodge (the roll; a success publishes parameters that only steps of this Move sequence
/// take), DivingTackle (no eligible tackler: it publishes "not used" and goes on), Shadowing
/// (no candidate). Left to the machine:
///
/// - a mover who ignores tackle zones when moving (no dodge at all), has Break Tackle or may
///   ignore the dodge modifiers after the roll;
/// - a second player on the square left (DivingTackle reads who stands there after the move);
/// - any opponent next to the square left, whatever his state, with Tentacles, Shadowing, a
///   property to tackle a dodging player (Diving Tackle) or one that makes dodging harder
///   (Prehensile Tail);
/// - a roll that fails (the re-roll, the fall): [`plain_step`] puts the dice back.
///
/// The modifiers are read off the position before the move, which gives what the step reads
/// after it: the two differ in the mover's own square only, and the sum counts opponents.
#[inline]
fn plain_dodge(pos: &Position, slot: Slot, from: Coord, to: Coord) -> Result<i32, Miss> {
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_MOVING)
        || p.has_prop(prop::CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL)
        || p.has_skill(SkillId::BreakTackle)
    {
        return Err(Miss::DodgeNeighbour);
    }
    if pos.board.count_at(from) != 1 {
        return Err(Miss::DodgeNeighbour);
    }
    let home = crate::board::is_home_slot(slot);
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || crate::board::is_home_slot(s) == home {
            continue;
        }
        let o = &pos.players[s as usize];
        if o.has_skill(SkillId::Tentacles)
            || o.has_skill(SkillId::Shadowing)
            || o.has_prop(prop::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER)
            || o.has_prop(prop::MAKES_DODGING_HARDER)
        {
            return Err(Miss::DodgeNeighbour);
        }
    }
    Ok((p.stats[stat::AG] as i32 + crate::steps::move_dodge::modifier_sum(pos, from, to)).max(2))
}

/// The acting-player flags a plain mover may have. Every other flag (standing up, jumping, held
/// in place, Blood Lust, a pending Fumblerooskie, a foul, a block, ...) leaves the command to
/// the machine.
const PLAIN_FLAGS: u32 = ap::GOES_FOR_IT | ap::TOOK_SQUARE | ap::HAS_MOVED | ap::DODGING;

/// The flags of a plain mover: also a mover that stood up, or stands up (see
/// [`plain_square`] for the one that has not moved yet). The Move sequence reads the two flags
/// only in what the fast paths call themselves (the rush and move-left tests, the retirement)
/// and in InitMoving's end of an action without a square ([`plain_end`]); the Select sequence
/// reads them in JumpUp and StandUp, which pass for a mover that has moved.
const MOVING_FLAGS: u32 = PLAIN_FLAGS | ap::STANDING_UP | ap::WAS_PRONE;

/// The acting player of a plain MOVE in a regular turn, or `None`. Excluded here:
///
/// - no acting player, any action but MOVE, any flag outside [`PLAIN_FLAGS`];
/// - a target selection (blitz, gaze), a defender or a last defender (Foul Appearance,
///   Trickster, Dump-Off and Tentacles read them);
/// - every turn mode but REGULAR, a finished game, an enforced timeout;
/// - a mover with a negatrait the activation rolls for (Animal Savagery, Bone Head, Really
///   Stupid, Take Root, Unchannelled Fury, Blood Lust), one that moves randomly or rushes after
///   a block (Ball and Chain), one with a once-only extra rush, one with the Wisdom
///   enhancement;
/// - the stalling mark with the stalling check on (StallingPlayer may roll).
#[inline]
fn plain_mover(pos: &Position, flags: u32) -> Result<(Slot, Option<SkillId>), Miss> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Err(Miss::NoActingPlayer);
    }
    if pos.acting.action != Some(PlayerAction::Move) {
        return Err(Miss::NotMoveAction);
    }
    if pos.acting.flags & !flags != 0 {
        return Err(Miss::ActingFlags);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.g.defender != NO_SLOT || pos.g.last_defender != NO_SLOT {
        return Err(Miss::Defender);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    if pos.g.timeout_enforced {
        return Err(Miss::TimeoutEnforced);
    }
    if pos.g.stalling && pos.g.options & opt::ENABLE_STALLING_CHECK != 0 {
        return Err(Miss::StallingMark);
    }
    let p = &pos.players[slot as usize];
    if p.wisdom_granted {
        return Err(Miss::Wisdom);
    }
    if p.has_prop(prop::MOVES_RANDOMLY) || p.has_prop(prop::GO_FOR_IT_AFTER_BLOCK) || p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
        return Err(Miss::SpecialMover);
    }
    // A negatrait whose roll this activation has seen is behind the mover: its step passes
    // (`hasUnusedSkill` on the activation's set; Animal Savagery also reads the player's own
    // set). The constants hold no re-roll state, so the steps take their first-roll branch.
    // Blood Lust stays with the machine.
    let used = &pos.acting.used_skills;
    let open = |s: SkillId| p.has_skill(s) && !used.has(s);
    if (p.has_skill(SkillId::AnimalSavagery)
        && !used.has(SkillId::AnimalSavagery)
        && !pos.used[slot as usize].has(SkillId::AnimalSavagery))
        || p.has_skill(SkillId::BloodLust)
    {
        return Err(Miss::Negatrait);
    }
    // Bone Head, Really Stupid, Take Root and Unchannelled Fury still to roll: one d6, and
    // nothing but the mark of the roll on success ([`plain_step`] rolls it, see
    // [`negatrait_minimum`]; the failure is the machine's). Take Root rolls only for a player
    // that started the activation standing (the constants give the step no old state of its
    // own); rooted players are pinned and left out by the paths. Two rolls are the machine's.
    let bone_head = open(SkillId::BoneHead);
    let take_root = open(SkillId::TakeRoot) && pos.acting.old_state.is_none_or(|s| s.base() == STANDING);
    let stupid = open(SkillId::ReallyStupid);
    let fury = open(SkillId::UnchannelledFury);
    let roll = match bone_head as u8 + take_root as u8 + stupid as u8 + fury as u8 {
        0 => None,
        1 if bone_head => Some(SkillId::BoneHead),
        1 if take_root => Some(SkillId::TakeRoot),
        1 if stupid => Some(SkillId::ReallyStupid),
        1 => Some(SkillId::UnchannelledFury),
        _ => return Err(Miss::Negatrait),
    };
    Ok((slot, roll))
}

/// What the one negatrait roll of a plain mover (action MOVE) needs, by the steps' own tests:
/// Bone Head and Take Root 2+; Really Stupid 2+ with a helping team-mate next to him, else 4+;
/// Unchannelled Fury by its action test (4+ for a MOVE).
#[inline]
fn negatrait_minimum(pos: &Position, slot: Slot, skill: SkillId) -> i32 {
    let good = match skill {
        SkillId::ReallyStupid => crate::steps::really_stupid::has_helping_adjacent_teammate(pos, slot),
        SkillId::UnchannelledFury => crate::steps::unchannelled_fury::good_conditions(pos.acting.action),
        _ => true,
    };
    if good {
        2
    } else {
        4
    }
}

/// What EndMoving (its end-of-action branch), the EndPlayerAction sequence and EndFeeding leave
/// of a plain mover without a touchdown: no defender, the stalling mark reset, no pass
/// coordinate, the acting player retired and cleared.
#[inline]
fn end_action(pos: &mut Position) {
    pos.g.defender = NO_SLOT;
    pos.g.stalling = false;
    pos.g.pass_coordinate = Coord::NONE;
    // Unported only for a Squig Rage player standing up and for the Wisdom enhancement, which
    // `plain_mover` left to the machine.
    let retired = change_player_action_to_none(pos);
    debug_assert!(retired.is_ok());
}

/// `Action::Move` with one square, for a plain mover (see [`plain_mover`]) whose step neither
/// dodges nor rushes. Besides `plain_mover`, left to the machine:
///
/// - a path that is not exactly one square; a square that is off the pitch, not next to the
///   mover or not free; square (0, 0) as either end (its packed word is the steps' "none");
/// - a mover without a state, pinned (rooted, chomped), without a move left, whose step is a
///   rush, or who stands in an opposing tackle zone (a dodge; with it go Tentacles, Shadowing
///   and Diving Tackle, which need an opponent with tackle zones next to the square left);
/// - trap doors on the pitch; a moving ball on the target square (a pick-up); a held ball that
///   is, or would be carried, in an end-zone column (the touchdown check).
#[inline]
fn plain_square<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits, at_select: bool) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    if !(at_select && slot != NO_SLOT && pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP) {
        return plain_step(m, ctx, a, w);
    }
    // The first square of a mover that stands up, given to InitSelecting: the Select sequence
    // stands him up on the way (StandUp: the MOVING base and the moved mark, without a roll
    // for a player with the movement for it; JumpUp only passes for a MOVE). The stand-up is
    // made first, the square is judged on what it leaves, and a square that is not plain
    // takes it back.
    let p = &pos.players[slot as usize];
    if p.stats[stat::MA] < MINIMUM_MOVE_TO_STAND_UP && !p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
        return Err(Miss::StandUpRoll);
    }
    let Some(state) = pos.board.state(slot) else { return Err(Miss::NoState) };
    let flags = pos.acting.flags;
    pos.board.set_state(slot, state.change_base(MOVING));
    pos.acting.set_flag(ap::HAS_MOVED, true);
    let answer = plain_step(m, ctx, a, w);
    if answer.is_err() {
        ctx.pos.board.set_state(slot, state);
        ctx.pos.acting.flags = flags;
    }
    answer
}

/// [`plain_square`] proper.
#[inline]
fn plain_step<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, w: &Waits) -> Result<Halt, Miss> {
    let pos = &ctx.pos;
    let (slot, roll) = plain_mover(pos, MOVING_FLAGS)?;
    // A mover that stands up and has not moved yet (the stand-up itself marks him moved): his
    // rush test reads the stand-up cost before the step and the counter after it, so "no rush
    // now" does not give "a move left afterwards".
    if pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP {
        return Err(Miss::ActingFlags);
    }
    if a.path.len() != 1 {
        return Err(Miss::PathLength);
    }
    let to = a.path.as_slice()[0];
    let from = pos.board.coord(slot);
    if !from.is_on_pitch() || !to.is_on_pitch() || from.pack() == 0 || to.pack() == 0 || from.distance_in_steps(to) != 1 {
        return Err(Miss::Square);
    }
    let Some(state) = pos.board.state(slot) else { return Err(Miss::NoState) };
    // InitActivation's state: with it, and one square more on the counter without a rush, a
    // further move is always possible (the rushes are left), so the command ends at the next
    // InitMoving.
    let activated = state.recover_tacklezones().change_eye_gouged(false);
    if state.is_pinned() {
        return Err(Miss::Pinned);
    }
    if !activated.is_able_to_move() {
        return Err(Miss::NotAbleToMove);
    }
    if pos.board.player_at(to) != NO_SLOT {
        return Err(Miss::SquareOccupied);
    }
    if pos.g.trap_doors {
        return Err(Miss::TrapDoors);
    }
    if !is_next_move_possible(pos, false) {
        return Err(Miss::NoMoveLeft);
    }
    if is_next_move_going_for_it(pos) {
        return Err(Miss::Rush);
    }
    // A step out of an opposing tackle zone is a dodge: the fast path makes the plain one (see
    // [`plain_dodge`]; 0 = no dodge).
    let dodge = if find_tacklezones(pos, slot) != 0 { plain_dodge(pos, slot, from, to)? } else { 0 };
    // `StepMove`: a ball that is not moving on the mover's square goes along.
    let rides = !pos.g.ball_moving && from == pos.g.ball;
    if pos.g.ball_in_play {
        if pos.g.ball_moving {
            if pos.g.ball == to {
                return Err(Miss::PickUp);
            }
        } else {
            let ball = if rides { to } else { pos.g.ball };
            if ball.is_on_pitch() && (ball.x == 0 || ball.x == FIELD_WIDTH - 1) {
                return Err(Miss::BallInEndZone);
            }
        }
    }

    // The one roll of a plain square, last of the tests: the negatrait the activation block
    // rolls for (Bone Head, Really Stupid, Take Root or Unchannelled Fury). Only with dice that can be taken back: a failed
    // roll puts them back and leaves the command, roll and all, to the machine.
    // After it the dodge roll (MoveDodge, later in the Move sequence), on the same terms: a
    // failed roll puts the dice back as they were before both.
    if roll.is_some() || dodge != 0 {
        let Some(before) = ctx.dice.snapshot() else { return Err(if roll.is_some() { Miss::Negatrait } else { Miss::Dodge }) };
        if let Some(skill) = roll {
            // What the roll needs, on the position the step meets: the steps of the Select
            // sequence before it change the mover's own state at most (the stand-up).
            let minimum = negatrait_minimum(pos, slot, skill);
            let rolled = ctx.dice.d6(RollKind::Other);
            if !skill_roll_successful(rolled, minimum) {
                ctx.dice = before;
                return Err(Miss::NegatraitFailed);
            }
        }
        if dodge != 0 {
            let rolled = ctx.dice.d6(RollKind::Dodge);
            if !skill_roll_successful(rolled, dodge) {
                ctx.dice = before;
                return Err(Miss::DodgeFailed);
            }
        }
        // Really Stupid marks through `mark_skill_used` (the player's own set as well when
        // the skill's use is kept outside the activation); the other three mark the
        // activation's set, which is what that function does for them too.
        if let Some(skill) = roll {
            if skill == SkillId::ReallyStupid {
                crate::steps::really_stupid::mark_skill_used(&mut ctx.pos, skill);
            } else {
                ctx.pos.acting.used_skills.insert(skill);
            }
        }
    }

    // From here on nothing is left to the machine.
    let pos = &mut ctx.pos;
    // InitMoving: the square is a move square without a rush, with a dodge or without.
    pos.acting.set_flag(ap::DODGING, dodge != 0);
    pos.acting.set_flag(ap::HAS_MOVED, true);
    pos.acting.set_flag(ap::TOOK_SQUARE, true);
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    pos.g.concession_possible = false;
    let mut rest = a.path;
    rest.pop_front();
    ctx.path = rest;
    // InitActivation.
    pos.board.set_state(slot, activated);
    // Move.
    pos.acting.current_move += 1;
    if rides {
        pos.g.ball = to;
    }
    pos.board.set_coord(slot, to);
    let rush = is_next_move_going_for_it(pos);
    pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    // EndMoving. (The defender is none already.) A next move is possible, see above: the next
    // Move sequence. The move squares of InitMoving are overwritten by Move's, and EndMoving's
    // are Move's again: one update, on the state all three end with.
    // The update's plan is known: a MOVE, a next move possible, a mover on the pitch square
    // `to` that does not move randomly, a REGULAR turn. So its squares are the free
    // neighbours (`moves::neighbour_squares`, held to the whole update where assertions run).
    debug_assert!(is_next_move_possible(pos, false));
    #[cfg(debug_assertions)]
    let want = {
        let mut whole = *pos;
        let updated = crate::moves::update_move_squares(&mut whole, false);
        assert!(updated.is_ok());
        whole.move_squares
    };
    crate::counters::add(crate::counters::MOVE_SQUARES, 1);
    crate::moves::neighbour_squares(pos, to);
    #[cfg(debug_assertions)]
    assert!(pos.move_squares.as_slice() == want.as_slice(), "the neighbour squares are not the update's");
    set_constant(&mut m.stack, &w.move_rest);
    m.wait_at(w.move_cur);
    Ok(Halt::Decision)
}

/// `Action::EndPlayerAction` given to InitMoving by a plain mover (see [`plain_mover`]).
/// Besides `plain_mover`, left to the machine: a touchdown (the turn ends).
#[inline]
fn plain_end<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    // (The end of an action runs no activation block: a roll still open stays open. Left to
    // the machine all the same; it does not occur in play at InitMoving.)
    if plain_mover(pos, MOVING_FLAGS)?.1.is_some() {
        return Err(Miss::Negatrait);
    }
    // The retirement of a Squig Rage player that stands up is unported.
    if pos.acting.flag(ap::STANDING_UP) && pos.players[pos.acting.slot as usize].has_skill(SkillId::SquigRage) {
        return Err(Miss::SpecialMover);
    }
    if check_touchdown(pos) {
        return Err(Miss::Touchdown);
    }
    // InitMoving: a player that took no square and stands up or was prone has not moved.
    if !pos.acting.flag(ap::TOOK_SQUARE)
        && (pos.acting.flag(ap::STANDING_UP) || pos.acting.old_state.is_some_and(|s| s.base() == PRONE))
    {
        pos.acting.set_flag(ap::HAS_MOVED, false);
    }
    end_action(pos);
    set_constant(&mut m.stack, &w.select_rest);
    m.wait_at(w.select_cur);
    Ok(Halt::Decision)
}

/// The declaration of a plain MOVE (`act::ACTIVATE` with MOVE) given to the InitSelecting of a
/// bare Select sequence while nobody is acting. The machine hands the command to the step,
/// which parks the player (`init_selecting::plain_move`: the acting-player change, the
/// stalling check, the stand-up movement, the move squares) and waits again; the stack is not
/// touched. The fast path calls the step's own function, so what is left to prove is the way
/// there and back. Left to the machine:
///
/// - any other declaration, a slot that is no slot;
/// - a target selection (the step's blitz arms), a finished game (the machine drops the stack);
/// - a player that is acting already (his retirement can be unported);
/// - a player that cannot be selected (the step waits again without a change);
/// - every turn mode but REGULAR and a player with a property the stalling check or the
///   retirement names as unported (pick-up partners, Squig Rage), so that `plain_move` cannot
///   answer unported after it changed the position. (Should it, the machine's own halt is
///   given: the step stays current with what it wrote.)
#[inline]
fn plain_activation<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action, cur: Entry) -> Result<Halt, Miss> {
    let pos = &mut ctx.pos;
    if a.b != PlayerAction::Move as i16 || a.a < 0 || a.a >= SLOTS as i16 {
        return Err(Miss::NotMoveDeclaration);
    }
    let slot = a.a as Slot;
    if pos.acting.slot != NO_SLOT {
        return Err(Miss::ActingPlayer);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    let selectable = pos.is_active_team(slot)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
        && !crate::init_selecting::interrupted_by_dump_off(pos, slot);
    if !selectable || !crate::limits::allows(pos, slot, Some(PlayerAction::Move)) {
        return Err(Miss::NotSelectable);
    }
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_CARRY_PARTNER) || p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return Err(Miss::UnportedProperty);
    }
    // From here on nothing is left to the machine.
    let mut e = cur;
    let parked = crate::init_selecting::plain_move(pos, &mut e, slot);
    debug_assert!(parked.is_ok());
    m.wait_at(e);
    if parked.is_err() {
        return Ok(Halt::Unported(e.step));
    }
    Ok(Halt::Decision)
}

/// What the end of a plain turn asks of the players, in one pass over the table. Left to the
/// machine:
///
/// - a player with the Wisdom enhancement (`refresh_players_for_turn_start` cannot take the
///   grant back: unported);
/// - a player with a state that has to miss the turn (the Baleful Hex removal: unported; the
///   step tests it only for the players it does not set active, the wider test hands more
///   positions back);
/// - a player with a state that stands team-mates up (PickMeUp asks a coach when one of them
///   has a prone team-mate near; without such a player the step finds nobody);
/// - a player marked as a stab or block target (EndSelecting's `clear_multi_block_targets`).
#[inline]
fn turn_end_players(pos: &Position) -> Result<(), Miss> {
    let with_state = pos.board.state_slots();
    let mut held = false;
    let mut s = 0;
    while s < SLOTS {
        let p = &pos.players[s];
        let on = with_state >> s & 1 == 1;
        held |= p.wisdom_granted | (on & (p.has_prop(prop::HAS_TO_MISS_TURN) | p.has_prop(prop::CAN_STAND_UP_TEAM_MATES)));
        s += 1;
    }
    if held {
        return Err(Miss::TurnEndPlayer);
    }
    let mut left = with_state;
    while left != 0 {
        let s = left.trailing_zeros() as Slot;
        left &= left - 1;
        if pos.board.state(s).is_some_and(|ps| ps.has_bit(BIT_SELECTED_STAB_TARGET | BIT_SELECTED_BLOCK_TARGET)) {
            return Err(Miss::BlockTargets);
        }
    }
    Ok(())
}

/// ForgoneStalling at the end of a REGULAR turn with CHECK_FORGO: with the stalling check on,
/// the first active ball carrier of the playing team (in team order) must not be considered
/// stalling (the step's own search and `select::is_considered_stalling`). A staller, and a
/// carrier that function cannot judge, are the machine's.
#[inline]
fn no_forgone_staller(pos: &Position) -> Result<(), Miss> {
    // (`has_ball` holds for nobody without a ball that is in play and not moving.)
    if pos.g.options & opt::ENABLE_STALLING_CHECK == 0 || !pos.g.ball_in_play || pos.g.ball_moving {
        return Ok(());
    }
    let base = if pos.g.home_playing { 0 } else { TEAM_SLOTS };
    let mut i = 0;
    while i < TEAM_SLOTS {
        let slot = (base + i) as Slot;
        i += 1;
        if has_ball(pos, slot) && pos.board.state(slot).is_some_and(|ps| ps.is_active()) {
            return match is_considered_stalling(pos, slot) {
                Ok(false) => Ok(()),
                _ => Err(Miss::Staller),
            };
        }
    }
    Ok(())
}

/// `Action::EndTurn` given to the InitSelecting of a bare Select sequence while nobody is
/// acting, in a REGULAR turn that ends neither the drive nor the half. The machine runs about
/// 70 steps: the rest of the Select sequence from its END_SELECTING label, the EndPlayerAction
/// sequence, PickMeUp, the inducement windows at the end of the own and of the opponent's
/// turn, the EndTurn sequence, the window at the start of the next turn and the Select
/// sequence up to its waiting InitSelecting. Of those, these change the position:
///
/// - StallingPlayer: the stalling mark reset; EndFeeding: no defender;
/// - the two end-of-turn windows: BETWEEN_TURNS and back to REGULAR, twice (the second hands
///   the play to the other team and back);
/// - EndTurn: the secret weapon marks, the stalling mark and the additional assists of the
///   team that played, the hand-over (the other team plays, its turn number, its turn not
///   started), the players refreshed for the turn, the move squares cleared, `start_turn`.
///
/// Every step function is the step's own (`steps::end_turn`); what is left to prove is that
/// the other steps do nothing. Left to the machine:
///
/// - an acting player (his retirement, the feeding, the stalling roll), a target selection;
/// - every turn mode but REGULAR, a finished game;
/// - a touchdown (the drive ends; asked without the pitch bounds, the widest of the three
///   forms the steps ask) and a turn that ends the half;
/// - a team with a wizard, a rock or a weather mage to offer in a window (either team, any
///   of the three: wider than the windows ask);
/// - the players of [`turn_end_players`] and the staller of [`no_forgone_staller`].
#[inline]
fn plain_end_turn<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, w: &Waits) -> Result<Halt, Miss> {
    if !w.turn_start_is_select {
        return Err(Miss::Stack);
    }
    let pos = &mut ctx.pos;
    if pos.acting.slot != NO_SLOT {
        return Err(Miss::ActingPlayer);
    }
    if pos.target.is_some() {
        return Err(Miss::TargetSelection);
    }
    if pos.g.turn_mode != TurnMode::Regular {
        return Err(Miss::TurnMode);
    }
    if pos.g.status == GameStatus::Finished {
        return Err(Miss::GameFinished);
    }
    if end_turn::check_touchdown(pos, false) {
        return Err(Miss::Touchdown);
    }
    if pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8 {
        return Err(Miss::NewHalf);
    }
    if (pos.turn[0].inducements | pos.turn[1].inducements) & (ind::SPELL_OR_ROCK | ind::WEATHER) != 0 {
        return Err(Miss::Inducement);
    }
    // Shadowing rolls of this turn: the machine's EndTurn clears their count.
    if pos.g.shadow_counts != [0; 4] {
        return Err(Miss::TurnEndPlayer);
    }
    turn_end_players(pos)?;
    no_forgone_staller(pos)?;

    // From here on nothing is left to the machine.
    // StallingPlayer (nobody acts), EndFeeding.
    pos.g.stalling = false;
    pos.g.defender = NO_SLOT;
    // The window at the end of the own turn, then the one at the end of the opponent's turn
    // (InitInducement hands the play to the window's team, EndInducement hands it back).
    end_turn::set_turn_mode(pos, TurnMode::BetweenTurns);
    end_turn::set_turn_mode(pos, TurnMode::Regular);
    end_turn::set_turn_mode(pos, TurnMode::BetweenTurns);
    end_turn::set_turn_mode(pos, TurnMode::Regular);
    // EndTurn, its REGULAR arm without a touchdown or a new half.
    end_turn::mark_played_and_secret_weapons(pos);
    pos.g.stalling = false;
    let home = pos.g.home_playing;
    if pos.turn[!home as usize].turn_nr >= 1 {
        if home {
            pos.g.home_additional_assists = 0;
        } else {
            pos.g.away_additional_assists = 0;
        }
    }
    pos.turn[!home as usize].cheering_fans_block_assist = if home { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    pos.g.home_playing = !home;
    let t = pos.active_turn();
    t.turn_nr += 1;
    t.set_flag(td::TURN_STARTED, false);
    t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
    let refreshed = end_turn::refresh_players_for_turn_start(pos);
    debug_assert!(refreshed.is_ok());
    pos.move_squares.clear();
    end_turn::start_turn(pos);
    set_constant(&mut m.stack, &w.select_rest);
    m.wait_at(w.select_cur);
    Ok(Halt::Decision)
}

/// The fast paths alone: `Ok(halt)` with machine and context as the machine would leave them,
/// or the reason with nothing changed.
#[inline]
pub fn fast_or_why<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Result<Halt, Miss> {
    if a.kind != act::MOVE && a.kind != act::END_PLAYER_ACTION && a.kind != act::ACTIVATE && a.kind != act::END_TURN {
        return Err(Miss::Command);
    }
    if !m.is_waiting() || m.forwarded().is_some() {
        return Err(Miss::NotWaiting);
    }
    let Some(&cur) = m.current() else { return Err(Miss::NotWaiting) };
    let w = waits();
    if cur == w.move_cur {
        if a.kind == act::ACTIVATE || a.kind == act::END_TURN {
            return Err(Miss::Command);
        }
        if !is_constant(&m.stack, &w.move_rest) {
            return Err(Miss::Stack);
        }
        if a.kind == act::MOVE {
            plain_square(m, ctx, a, w, false)
        } else {
            plain_end(m, ctx, w)
        }
    } else if cur == w.select_cur {
        if a.kind == act::END_PLAYER_ACTION {
            return Err(Miss::Command);
        }
        if !is_constant(&m.stack, &w.select_rest) {
            return Err(Miss::Stack);
        }
        if a.kind == act::MOVE {
            plain_square(m, ctx, a, w, true)
        } else if a.kind == act::END_TURN {
            plain_end_turn(m, ctx, w)
        } else {
            plain_activation(m, ctx, a, cur)
        }
    } else {
        Err(Miss::WaitingStep)
    }
}

/// [`fast_or_why`] without the reason: `Some(halt)` with machine and context as the machine
/// would leave them, or `None` with nothing changed.
#[inline]
pub fn fast<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
    fast_or_why(m, ctx, a).ok()
}

/// `Steps::shortcut` of the BB2025 rule set: [`fast`]. A build with debug assertions holds
/// every answer to the machine: after a fast path the machine runs the command on the state
/// kept from before, and halt, position, path, stack (every live entry), waiting step,
/// forwarded command and the dice's draw count must be the same; after a `None` nothing may
/// have changed. (The machine's result is the one that stays.)
#[inline]
pub fn shortcut<D: Dice>(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
    #[cfg(debug_assertions)]
    {
        let (m0, pos0, path0, calls0) = (*m, ctx.pos, ctx.path, ctx.dice.main_calls());
        let dice0 = ctx.dice.snapshot();
        assert!(mark_holds(m), "a marked stack is not its constant");
        let answer = fast(m, ctx, a);
        assert!(mark_holds(m), "a fast path left a marked stack that is not its constant");
        match answer {
            None => {
                assert!(same_machine(m, &m0) && same_position(&ctx.pos, &pos0) && ctx.path == path0, "a fast path gave up after a change");
                assert!(ctx.dice.main_calls() == calls0, "a fast path gave up after a roll");
            }
            Some(h) => {
                let (m1, pos1, path1, calls1) = (*m, ctx.pos, ctx.path, ctx.dice.main_calls());
                *m = m0;
                ctx.pos = pos0;
                ctx.path = path0;
                // A fast path that rolled: the machine rolls the same dice again.
                if calls1 != calls0 {
                    match dice0 {
                        Some(dice0) => ctx.dice = dice0,
                        None => panic!("a fast path rolled dice that cannot be taken back"),
                    }
                }
                let mut fx = Fx::new();
                let want = m.apply_generic::<crate::rules::Bb25<D>>(ctx, *a, &mut fx);
                assert!(want == h, "fast path halt {h:?}, machine {want:?}");
                assert!(same_machine(m, &m1), "fast path and machine differ in the stack");
                assert!(same_position(&ctx.pos, &pos1), "fast path and machine differ in the position");
                assert!(ctx.path == path1, "fast path and machine differ in the path");
                assert!(ctx.dice.main_calls() == calls1, "fast path and machine differ in the draws of the dice");
            }
        }
        answer
    }
    #[cfg(not(debug_assertions))]
    {
        fast(m, ctx, a)
    }
}

/// Two machines are the same: the live stack entries (every field), the current step, whether
/// it waits, the forwarded command, the count of bad gotos.
pub fn same_machine(a: &Machine<Action>, b: &Machine<Action>) -> bool {
    a.stack.entries() == b.stack.entries()
        && a.current() == b.current()
        && a.is_waiting() == b.is_waiting()
        && a.forwarded() == b.forwarded()
        && a.bad_gotos == b.bad_gotos
}

/// Two positions are the same, field for field. (The board through its readers: per slot the
/// square, the state and the arrival stamp, the counter, per pitch square its player and
/// count, and the derived square sets. The move squares in their order.)
pub fn same_position(a: &Position, b: &Position) -> bool {
    // Every field is named, so a new one does not go unseen.
    let Position { target, folded_blitz_target, g, acting, turn, board, players, used, move_squares } = a;
    if *target != b.target
        || *folded_blitz_target != b.folded_blitz_target
        || *g != b.g
        || *acting != b.acting
        || *turn != b.turn
        || *used != b.used
        || move_squares.as_slice() != b.move_squares.as_slice()
    {
        return false;
    }
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        if players[s] != b.players[s]
            || board.coord(slot) != b.board.coord(slot)
            || board.state(slot) != b.board.state(slot)
            || board.arrival(slot) != b.board.arrival(slot)
        {
            return false;
        }
        s += 1;
    }
    if board.arrival_counter() != b.board.arrival_counter()
        || board.state_slots() != b.board.state_slots()
        || board.blocked_or_moving() != b.board.blocked_or_moving()
        || board.occupied_squares() != b.board.occupied_squares()
        || board.tacklezone_squares(true) != b.board.tacklezone_squares(true)
        || board.tacklezone_squares(false) != b.board.tacklezone_squares(false)
    {
        return false;
    }
    let mut i = 0;
    while i < SQUARES {
        let c = Coord::from_index(i);
        if board.player_at(c) != b.board.player_at(c) || board.count_at(c) != b.board.count_at(c) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::is_home_slot;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::moves::tests::{random_position, Rng};
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
    use crate::rules::Bb25;
    use crate::state::SkillSet;

    type R = Bb25<SeededDice>;

    /// The negatraits a plain square rolls for.
    const ROLLED: [SkillId; 4] = [SkillId::BoneHead, SkillId::TakeRoot, SkillId::ReallyStupid, SkillId::UnchannelledFury];

    /// Blood Lust first, the others twice as often (the generator's draw).
    const NEGATRAITS: [SkillId; 6] = [
        SkillId::BloodLust,
        SkillId::AnimalSavagery,
        SkillId::BoneHead,
        SkillId::ReallyStupid,
        SkillId::TakeRoot,
        SkillId::UnchannelledFury,
    ];

    /// A random position made plainer in random steps, so that the predicates hold often
    /// while every exclusion still occurs.
    fn position(r: &mut Rng) -> Position {
        let mut pos = random_position(r);
        if r.below(8) != 0 {
            pos.g.turn_mode = TurnMode::Regular;
        }
        if r.below(8) != 0 {
            pos.acting.action = Some(PlayerAction::Move);
        }
        if r.below(8) != 0 {
            pos.g.defender = NO_SLOT;
        }
        if r.below(6) != 0 {
            pos.acting.flags &= PLAIN_FLAGS;
        }
        if r.below(4) == 0 {
            pos.acting.flags |= ap::TOOK_SQUARE;
        }
        if r.below(3) == 0 {
            pos.g.options |= opt::ENABLE_STALLING_CHECK;
            pos.g.stalling = r.below(3) == 0;
        }
        pos.g.trap_doors = r.below(20) == 0;
        pos.g.timeout_enforced = r.below(20) == 0;
        if r.below(40) == 0 {
            pos.g.status = GameStatus::Finished;
        }
        if r.below(30) == 0 {
            pos.target = Some(crate::state::TargetSel::NEW);
        }
        // For the declaration: often nobody acts, the players are mostly active, and some hold
        // a property the stalling check does not port.
        let nobody = r.below(3) == 0;
        if nobody {
            pos.acting = crate::state::Acting::NONE;
        }
        for slot in 0..SLOTS as Slot {
            if let Some(st) = pos.board.state(slot) {
                if r.below(3) != 0 {
                    let base = if r.below(4) == 0 { PRONE } else { STANDING };
                    pos.board.set_state(slot, if r.below(6) == 0 { st.change_base(base) } else { st.change_base(base).change_active(true) });
                }
            }
            if r.below(40) == 0 {
                let wanted = if r.below(2) == 0 { prop::CAN_CARRY_PARTNER } else { prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION };
                if let Some(skill) = SkillId::ALL.iter().find(|s| crate::props::skill_props(**s).has(wanted)) {
                    let mut skills = *pos.players[slot as usize].skills();
                    skills.insert(*skill);
                    pos.players[slot as usize].set_skills(skills);
                }
            }
            // For the dodge: a skill that acts on one, as a neighbour's or as the mover's.
            if r.below(60) == 0 {
                let skill = [SkillId::Tentacles, SkillId::Shadowing, SkillId::DivingTackle, SkillId::PrehensileTail, SkillId::BreakTackle][r.below(5) as usize];
                let mut skills = *pos.players[slot as usize].skills();
                skills.insert(skill);
                pos.players[slot as usize].set_skills(skills);
            }
        }
        if nobody {
            // The ball: often held by a player (the stalling check of the declaration).
            let holder = r.below(SLOTS as u64) as Slot;
            if r.below(2) == 0 && pos.board.coord(holder).is_on_pitch() {
                pos.g.ball = pos.board.coord(holder);
                pos.g.ball_in_play = true;
                pos.g.ball_moving = r.below(6) == 0;
                if r.below(2) == 0 {
                    pos.g.options |= opt::ENABLE_STALLING_CHECK;
                    pos.g.stalling = r.below(6) == 0;
                    pos.g.home_playing = is_home_slot(holder);
                }
            }
            return pos;
        }
        // Thin the crowd: most players leave the pitch.
        let keep = r.below(5);
        for slot in 0..SLOTS as Slot {
            if slot != pos.acting.slot && r.below(8) >= keep {
                pos.board.remove_coord(slot);
            }
        }
        let slot = pos.acting.slot;
        if slot != NO_SLOT {
            if r.below(8) != 0 {
                pos.board.set_state(slot, PState(MOVING | BIT_ACTIVE));
            }
            if r.below(8) != 0 {
                pos.acting.old_state = Some(PState(if r.below(6) == 0 { PRONE } else { STANDING } | BIT_ACTIVE));
            }
            if r.below(8) != 0 && !pos.board.coord(slot).is_on_pitch() {
                pos.board.set_coord(slot, Coord::new(r.below(26) as i8, r.below(15) as i8));
            }
            if r.below(3) != 0 {
                pos.acting.current_move = r.below(1 + pos.players[slot as usize].stats[crate::state::stat::MA].max(0) as u64 + 3) as i16;
            }
            // A mover that stood up (either flag alone as well).
            if r.below(4) == 0 {
                pos.acting.flags |= [ap::STANDING_UP | ap::WAS_PRONE, ap::STANDING_UP, ap::WAS_PRONE][r.below(3) as usize];
            }
            // A mover with negatraits, each mostly rolled for already (in the activation's
            // set; Animal Savagery also in the player's own).
            if r.below(4) == 0 {
                let mut skills = *pos.players[slot as usize].skills();
                for _ in 0..1 + r.below(2) {
                    let skill = NEGATRAITS[r.below(NEGATRAITS.len() as u64 + 2).min(NEGATRAITS.len() as u64 - 1) as usize];
                    skills.insert(skill);
                    match r.below(8) {
                        0 => {}
                        1 if skill != SkillId::AnimalSavagery => {}
                        1 | 2 => pos.used[slot as usize].insert(skill),
                        _ => pos.acting.used_skills.insert(skill),
                    }
                }
                pos.players[slot as usize].set_skills(skills);
            } else if r.below(6) == 0 {
                // The one roll the squares make, still open.
                let mut skills = *pos.players[slot as usize].skills();
                skills.insert(ROLLED[r.below(4) as usize]);
                pos.players[slot as usize].set_skills(skills);
            }
            // The ball: nowhere, on the mover, next to him, moving or held.
            let at = pos.board.coord(slot);
            match r.below(5) {
                0 => {}
                1 | 2 => {
                    pos.g.ball = at;
                    pos.g.ball_in_play = true;
                    pos.g.ball_moving = r.below(6) == 0;
                }
                _ => {
                    pos.g.ball = Coord::new(at.x.saturating_add(r.below(3) as i8 - 1), at.y.saturating_add(r.below(3) as i8 - 1));
                    pos.g.ball_in_play = r.below(4) != 0;
                    pos.g.ball_moving = r.below(2) == 0;
                }
            }
        }
        pos
    }

    /// The command: a one-square path to a neighbour (mostly), other paths, the end of the
    /// action, and a command no fast path takes.
    fn command(r: &mut Rng, pos: &Position) -> Action {
        let at = if pos.acting.slot == NO_SLOT { Coord::new(5, 5) } else { pos.board.coord(pos.acting.slot) };
        let step = |r: &mut Rng, c: Coord| Coord::new(c.x.saturating_add(r.below(3) as i8 - 1), c.y.saturating_add(r.below(3) as i8 - 1));
        if pos.acting.slot == NO_SLOT || r.below(12) == 0 {
            // A declaration: mostly a MOVE of a player on the pitch.
            let holder = pos.board.player_at(pos.g.ball);
            let slot = match r.below(10) {
                0 => r.below(80) as i16 - 8,
                1..=4 if holder != NO_SLOT => holder as i16,
                _ => r.below(SLOTS as u64) as i16,
            };
            let declared = match r.below(8) {
                0 => PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize],
                _ => PlayerAction::Move,
            };
            if r.below(10) != 0 {
                return Action::new(act::ACTIVATE, slot, declared as i16);
            }
        }
        match r.below(12) {
            0..=6 => Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[step(r, at)]).unwrap() },
            7 => {
                let first = step(r, at);
                Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[first, step(r, first)]).unwrap() }
            }
            8 => Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[Coord::new(r.below(26) as i8, r.below(15) as i8)]).unwrap() },
            9 | 10 => Action::new(act::END_PLAYER_ACTION, 0, 0),
            _ => Action::new(act::END_TURN, 0, 0),
        }
    }

    /// Wherever a fast path answers, the machine leaves the same halt, position, dice, path and
    /// machine (stack, waiting step, forwarded command); wherever it does not, it changed
    /// nothing. Over random positions at both waiting steps, with stacks that are and are not
    /// the bare sequence.
    #[test]
    fn the_fast_paths_equal_the_machine_on_random_positions() {
        let w = waits();
        assert_eq!((w.select_cur.step, w.select_rest.len()), (StepId::InitSelecting, 18));
        assert_eq!((w.move_cur.step, w.move_rest.len()), (StepId::InitMoving, 45));
        let mut r = Rng(0x9E37_79B9_7F4A_7C15);
        let mut fx = Box::new(Fx::new());
        assert_eq!((w.select_rest.mark(), w.move_rest.mark()), (MARK_SELECT, MARK_MOVE));
        let (mut n, mut hits) = (0u32, [0u32; 4]);
        let (mut carried, mut by_mark, mut by_compare, mut activated_carrier) = (0u32, 0u32, 0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        // Fast paths of a mover with each negatrait (settled) and of one that stood up: by
        // square / end of action.
        let (mut settled, mut stood_up) = ([[0u32; 6]; 2], [0u32; 2]);
        // Squares that rolled: at InitMoving / InitSelecting, for Bone Head / Take Root.
        let mut rolled = [[0u32; 4]; 2];
        // Really Stupid rolls with and without a helping team-mate (2+ and 4+).
        let mut helped = [0u32; 2];
        // First squares of a mover that stands up on the way (InitSelecting).
        let mut stands = 0u32;
        let mut turn_ends = 0u32;
        // Squares with a dodge roll: all, with a negatrait roll before it, at InitSelecting.
        let mut dodges = [0u32; 3];
        for i in 0..120_000u32 {
            let pos = position(&mut r);
            let a = command(&mut r, &pos);
            let at_select = if a.kind == act::ACTIVATE { r.below(8) != 0 } else { r.below(2) == 0 };
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            // Sometimes not the bare sequence: a step below it, or a payload that differs.
            // Sometimes the bare sequence without its mark (pushed entry by entry), and once
            // in a while a stack that is the other constant, mark and all.
            match r.below(14) {
                0 => assert!(m0.stack.insert(0, Entry::new(StepId::EndTurn))),
                1 => {
                    let at = r.below(m0.stack.len() as u64) as usize;
                    m0.stack.entries_mut()[at].p[5] ^= 1;
                }
                2 => {
                    let mut e = cur;
                    e.p[4] ^= 1;
                    m0 = Machine::at_decision(rest, e);
                }
                3..=6 => {
                    let mut plain = Stack::new();
                    for e in rest.entries() {
                        assert!(plain.push(*e));
                    }
                    assert_eq!(plain.mark(), 0);
                    m0 = Machine::at_decision(plain, cur);
                }
                7 if r.below(4) == 0 => {
                    m0 = Machine::at_decision(if at_select { w.move_rest } else { w.select_rest }, cur);
                }
                _ => {}
            }
            assert!(mark_holds(&m0));
            let marked = m0.stack.mark() != 0;
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer.ok() {
                None => {
                    misses[answer.unwrap_err() as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Some(h) => {
                    by_mark += marked as u32;
                    by_compare += !marked as u32;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(same_position(&c.pos, &gc.pos), "case {i}: position\n fast {:?} {:?}\n want {:?} {:?}", c.pos.acting, c.pos.g, gc.pos.acting, gc.pos.g);
                    assert!(c.path == gc.path && c.dice == gc.dice, "case {i}: path or dice");
                    // The dice moved only for the one negatrait roll of a square: a mover
                    // with Bone Head or Take Root still open, who has it marked afterwards.
                    // Or for the dodge roll of a square left in an opposing tackle zone (the
                    // mover is then marked as dodging), or for both.
                    let dodged = a.kind == act::MOVE && c.pos.acting.flag(ap::DODGING);
                    if a.kind == act::MOVE {
                        assert_eq!(dodged, find_tacklezones(&ctx0.pos, ctx0.pos.acting.slot) != 0, "case {i}: a dodge without a tackle zone, or none in one");
                    }
                    dodges[0] += dodged as u32;
                    assert!(c.dice != ctx0.dice || !dodged, "case {i}: a dodge without a roll");
                    let (before, after) = (&ctx0.pos.acting.used_skills, &c.pos.acting.used_skills);
                    let marks = ROLLED.map(|s| !before.has(s) && after.has(s));
                    let marked = marks.iter().filter(|m| **m).count();
                    assert_eq!(c.dice.main_calls() - ctx0.dice.main_calls(), marked as u64 + dodged as u64, "case {i}: the draws");
                    dodges[1] += (dodged && marked == 1) as u32;
                    dodges[2] += (dodged && at_select) as u32;
                    if c.dice != ctx0.dice && marked != 0 {
                        assert!(a.kind == act::MOVE, "case {i}: a roll off the squares");
                        assert!(marked == 1, "case {i}: a roll without its one mark");
                        let which = marks.iter().position(|m| *m).unwrap();
                        rolled[at_select as usize][which] += 1;
                        if ROLLED[which] == SkillId::ReallyStupid {
                            let help = crate::steps::really_stupid::has_helping_adjacent_teammate(&ctx0.pos, ctx0.pos.acting.slot);
                            helped[help as usize] += 1;
                        }
                    }
                    // The stack behaves as the machine's from here on (its runs included):
                    // the same publish walk.
                    assert_eq!(h, Halt::Decision, "case {i}");
                    // (The end of a turn has its own test below.)
                    if a.kind == act::END_TURN {
                        assert!(at_select && ctx0.pos.acting.slot == NO_SLOT, "case {i}: an end of turn off its path");
                        turn_ends += 1;
                        continue;
                    }
                    assert!(a.kind != act::END_PLAYER_ACTION || !at_select, "InitSelecting takes no EndPlayerAction fast path");
                    assert!(a.kind != act::ACTIVATE || at_select, "InitMoving takes no declaration");
                    hits[(at_select as usize) << 1 | (a.kind == act::MOVE) as usize] += 1;
                    if a.kind != act::ACTIVATE {
                        let mover = &ctx0.pos.players[ctx0.pos.acting.slot as usize];
                        let end = (a.kind != act::MOVE) as usize;
                        for (k, skill) in NEGATRAITS.iter().enumerate() {
                            settled[end][k] += mover.has_skill(*skill) as u32;
                        }
                        stood_up[end] += (ctx0.pos.acting.flags & (ap::STANDING_UP | ap::WAS_PRONE) != 0) as u32;
                        if at_select && ctx0.pos.acting.flags & (ap::STANDING_UP | ap::HAS_MOVED) == ap::STANDING_UP {
                            stands += 1;
                            assert!(c.pos.acting.flag(ap::HAS_MOVED) && c.pos.acting.flag(ap::STANDING_UP), "case {i}");
                        }
                    }
                    carried += (a.kind == act::MOVE && c.pos.g.ball != ctx0.pos.g.ball) as u32;
                    activated_carrier += (a.kind == act::ACTIVATE && c.pos.g.stalling && !ctx0.pos.g.stalling) as u32;
                }
            }
        }
        let all: u32 = hits.iter().sum();
        println!(
            "FASTPATH random positions={n} fast={all} ({:.1}%) | InitMoving<-EndPlayerAction {} InitMoving<-Move {} InitSelecting<-Move {} \
             InitSelecting<-ActivatePlayer Move {} | stack known by its mark {by_mark}, by comparison {by_compare} | moves that carried the \
             ball {carried}, declarations that marked a staller {activated_carrier}",
            100.0 * all as f64 / n as f64,
            hits[0],
            hits[1],
            hits[3],
            hits[2]
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH random misses by first failed test: {ranked:?} (index = Miss as usize)");
        assert!(hits.iter().all(|h| *h > 500), "{hits:?}");
        assert!(by_mark > 1_000 && by_compare > 500, "{by_mark} {by_compare}");
        assert!(carried > 50 && activated_carrier > 5, "{carried} {activated_carrier}");
        println!("FASTPATH random fast paths of a mover with a settled negatrait [square, end] x {NEGATRAITS:?}: {settled:?}; of a mover that stood up: {stood_up:?}");
        // Blood Lust never; every other negatrait and the stood-up mover on both paths.
        assert!(settled.iter().all(|row| row[0] == 0 && row[1..].iter().all(|n| *n > 10)), "{settled:?}");
        assert!(stood_up.iter().all(|n| *n > 30), "{stood_up:?}");
        println!(
            "FASTPATH random first squares of a mover that stands up on the way: {stands}; left to the machine for the stand-up roll: {}",
            misses[Miss::StandUpRoll as usize]
        );
        assert!(stands > 20 && misses[Miss::StandUpRoll as usize] > 5, "{stands}");
        println!(
            "FASTPATH random squares with the negatrait roll [InitMoving, InitSelecting] x {ROLLED:?}: {rolled:?}; Really Stupid [alone, helped]: {helped:?}; failed rolls left to the machine: {}",
            misses[Miss::NegatraitFailed as usize]
        );
        assert!(rolled.iter().flatten().all(|n| *n > 10) && misses[Miss::NegatraitFailed as usize] > 10, "{rolled:?}");
        assert!(helped.iter().all(|n| *n > 10), "{helped:?}");
        // Nearly every reason occurs (the machine of this test always waits; no player holds
        // the Wisdom enhancement). The reasons of the end of a turn have their own test.
        assert!(misses[..=Miss::UnportedProperty as usize].iter().filter(|m| **m == 0).count() <= 4, "{misses:?}");
        println!("FASTPATH random ends of a turn among these positions: {turn_ends}");
        println!(
            "FASTPATH random squares with a dodge roll [all, after a negatrait roll, at InitSelecting]: {dodges:?}; failed dodges left to the machine: {}; \
             dodges left to the machine for the mover or a neighbour: {}",
            misses[Miss::DodgeFailed as usize],
            misses[Miss::DodgeNeighbour as usize]
        );
        assert!(dodges[0] > 60 && dodges[1] > 3 && dodges[2] > 25, "{dodges:?}");
        assert!(misses[Miss::DodgeFailed as usize] > 50 && misses[Miss::DodgeNeighbour as usize] > 20, "{misses:?}");
    }

    /// A random position as a turn ends: players of both teams all over the pitch and in the
    /// boxes, in the states play leaves them in (and now and then any state), a ball that is
    /// held, loose or off the pitch, turn data, marks and scalars a turn change resets, and
    /// in random steps what the fast path leaves to the machine.
    fn turn_end_position(r: &mut Rng) -> Position {
        use crate::pstate::{BIT_USED_PRO, BLOCKED, FALLING, HIT_ON_GROUND, KNOCKED_OUT, RESERVE, STUNNED};
        let mut pos = Position::blank();
        pos.g.home_playing = r.below(2) == 0;
        let plain = r.below(4) != 0;
        for slot in 0..SLOTS as Slot {
            if r.below(3) == 0 {
                continue;
            }
            let boxed = r.below(10) == 0;
            let c = if boxed { Coord::new(crate::geom::RSV_HOME_X, r.below(12) as i8) } else { Coord::new(r.below(26) as i8, r.below(15) as i8) };
            // (Now and then two players on one square.)
            if !boxed && pos.board.player_at(c) != NO_SLOT && r.below(8) != 0 {
                continue;
            }
            pos.board.set_coord(slot, c);
            let base = if boxed {
                [RESERVE, KNOCKED_OUT][r.below(2) as usize]
            } else {
                match r.below(16) {
                    0 | 1 => PRONE,
                    2 | 3 => STUNNED,
                    4 => MOVING,
                    5 => BLOCKED,
                    6 => FALLING,
                    7 => HIT_ON_GROUND,
                    8 if !plain => r.below(20) as u32,
                    _ => STANDING,
                }
            };
            let mut bits = 0;
            if r.below(2) == 0 {
                bits |= BIT_ACTIVE;
            }
            if r.below(8) == 0 {
                bits |= BIT_USED_PRO;
            }
            if !plain && r.below(60) == 0 {
                bits |= [BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET][r.below(2) as usize];
            }
            pos.board.set_state(slot, PState(base | bits));
            let mut skills = SkillSet::EMPTY;
            if r.below(6) == 0 {
                skills.insert(SkillId::ALL[r.below(SkillId::COUNT as u64) as usize]);
            }
            if r.below(40) == 0 {
                skills.insert(SkillId::SecretWeapon);
            }
            if !plain && r.below(60) == 0 {
                skills.insert(SkillId::PickMeUp);
            }
            let mut temp = crate::props::PropSet::EMPTY;
            if !plain && r.below(80) == 0 {
                temp.0[(prop::HAS_TO_MISS_TURN.0 >> 6) as usize] |= 1 << (prop::HAS_TO_MISS_TURN.0 & 63);
            }
            pos.players[slot as usize] = crate::state::PlayerData::new([1 + r.below(9) as i8, 3, 3, 4, 9], skills, temp);
            if !plain && r.below(120) == 0 {
                pos.players[slot as usize].wisdom_granted = true;
            }
            for skill in [SkillId::Dodge, SkillId::Pro, SkillId::SureFeet, SkillId::Leader, SkillId::RaidingParty] {
                if r.below(6) == 0 {
                    pos.used[slot as usize].insert(skill);
                }
            }
        }
        for t in 0..2 {
            pos.turn[t].turn_nr = if r.below(6) == 0 { 8 } else { r.below(8) as i16 };
            pos.turn[t].flags = r.below(1 << 13) as u16;
            pos.turn[t].acted = r.below(1 << 32) as u32;
            pos.turn[t].blitzing = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
            pos.turn[t].rerolls = r.below(4) as i8;
            pos.turn[t].cheering_fans_block_assist = r.below(3) as i8;
            if !plain && r.below(12) == 0 {
                pos.turn[t].inducements = 1 << r.below(7);
            }
        }
        pos.g.home_additional_assists = r.below(3) as i8;
        pos.g.away_additional_assists = r.below(3) as i8;
        pos.g.stalling = r.below(3) == 0;
        if r.below(2) == 0 {
            pos.g.options |= opt::ENABLE_STALLING_CHECK;
        }
        pos.g.half = 1 + r.below(2) as i8;
        pos.g.defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.last_defender = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.thrower = if r.below(3) == 0 { r.below(SLOTS as u64) as Slot } else { NO_SLOT };
        pos.g.defender_action = if r.below(4) == 0 { Some(PlayerAction::Block) } else { None };
        pos.g.thrower_action = if r.below(4) == 0 { Some(PlayerAction::Pass) } else { None };
        pos.g.pass_coordinate = if r.below(4) == 0 { Coord::new(r.below(26) as i8, r.below(15) as i8) } else { Coord::NONE };
        pos.g.timeout_enforced = r.below(6) == 0;
        pos.g.concession_possible = r.below(2) == 0;
        pos.g.trap_doors = r.below(12) == 0;
        pos.g.secret_weapon_used = [if r.below(8) == 0 { 1 << r.below(32) } else { 0 }, 0];
        pos.g.last_turn_mode = [None, Some(TurnMode::Regular), Some(TurnMode::BetweenTurns), Some(TurnMode::Kickoff)][r.below(4) as usize];
        pos.g.turn_mode_null = r.below(30) == 0;
        if !plain && r.below(3) == 0 {
            pos.g.turn_mode = TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize];
        }
        if !plain && r.below(12) == 0 {
            pos.g.status = GameStatus::Finished;
        }
        if !plain && r.below(10) == 0 {
            pos.target = Some(crate::state::TargetSel::NEW);
        }
        // The ball: nowhere, held (often by the team that plays, now and then in an end
        // zone), loose on a square, moving.
        let holder = r.below(SLOTS as u64) as Slot;
        match r.below(6) {
            0 => {}
            1 => {
                pos.g.ball = Coord::new(r.below(26) as i8, r.below(15) as i8);
                pos.g.ball_in_play = r.below(4) != 0;
                pos.g.ball_moving = r.below(2) == 0;
            }
            _ => {
                let mut at = pos.board.coord(holder);
                if at.is_on_pitch() {
                    if r.below(10) == 0 {
                        at = Coord::new(if r.below(2) == 0 { 0 } else { FIELD_WIDTH - 1 }, at.y);
                        if pos.board.player_at(at) == NO_SLOT {
                            pos.board.set_coord(holder, at);
                        }
                    }
                    pos.g.ball = at;
                    pos.g.ball_in_play = r.below(10) != 0;
                    pos.g.ball_moving = r.below(10) == 0;
                }
            }
        }
        // Nobody acts, mostly; else an acting player, or nobody with fields left behind.
        match r.below(8) {
            0 => {
                pos.acting.slot = r.below(SLOTS as u64) as Slot;
                pos.acting.action = Some(PlayerAction::Move);
            }
            1 => {
                pos.acting.action = [None, Some(PlayerAction::Move), Some(PlayerAction::BlitzMove)][r.below(3) as usize];
                pos.acting.flags = r.below(1 << 25) as u32;
                pos.acting.current_move = r.below(9) as i16;
                pos.acting.strength = r.below(6) as i16;
                pos.acting.old_state = Some(PState(STANDING));
                pos.acting.used_skills.insert(SkillId::Dodge);
            }
            _ => {}
        }
        for _ in 0..r.below(4) {
            pos.move_squares.add(crate::state::MoveSq { c: Coord::new(r.below(26) as i8, r.below(15) as i8), dodge: r.below(7) as u8, gfi: r.below(4) as u8 });
        }
        pos
    }

    /// The end of a plain turn ([`plain_end_turn`]): wherever the fast path answers, the
    /// machine leaves the same halt, position, dice, path and machine; wherever it does not,
    /// nothing changed. Over random positions as a turn ends, at both waiting steps, with
    /// stacks that are and are not the bare sequence. Every reason of its own occurs, and so
    /// does every change the turn end makes.
    #[test]
    fn the_end_of_a_plain_turn_equals_the_machine_on_random_positions() {
        use crate::pstate::STUNNED;
        let w = waits();
        // The Select sequence a turn starts with is the constant one, waiting step and all.
        assert!(w.turn_start_is_select);
        let mut r = Rng(0x51A7_E0FF_1CE5_EED5);
        let mut fx = Box::new(Fx::new());
        let (mut n, mut hits) = (0u32, 0u32);
        let mut misses = [0u32; Miss::COUNT];
        // What the answered turn ends did: stunned players turned, busy players stood up,
        // used-Pro marks cleared, per-turn skills freed, secret weapons marked, a carrier of
        // the team that played judged for stalling (not stalling), assists reset, moves
        // squares cleared, a marked stack on the way in.
        let (mut turned, mut stood, mut pro, mut freed, mut weapons, mut carriers, mut assists, mut squares, mut by_mark) =
            (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        let mut junk_acting = 0u32;
        for i in 0..60_000u32 {
            let pos = turn_end_position(&mut r);
            let a = Action::new(act::END_TURN, 0, 0);
            let at_select = r.below(10) != 0;
            let (cur, rest) = if at_select { (w.select_cur, w.select_rest) } else { (w.move_cur, w.move_rest) };
            let mut m0: Machine<Action> = Machine::at_decision(rest, cur);
            match r.below(14) {
                0 => assert!(m0.stack.insert(0, Entry::new(StepId::EndTurn))),
                1 => {
                    let at = r.below(m0.stack.len() as u64) as usize;
                    m0.stack.entries_mut()[at].p[5] ^= 1;
                }
                2 => {
                    let mut e = cur;
                    e.p[4] ^= 1;
                    m0 = Machine::at_decision(rest, e);
                }
                3..=6 => {
                    let mut bare = Stack::new();
                    for e in rest.entries() {
                        assert!(bare.push(*e));
                    }
                    m0 = Machine::at_decision(bare, cur);
                }
                _ => {}
            }
            assert!(mark_holds(&m0));
            let ctx0 = Ctx { pos, dice: SeededDice::new(i as u64), path: Path::EMPTY };
            let mut m = m0;
            let mut c = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
            n += 1;
            let answer = fast_or_why(&mut m, &mut c, &a);
            assert!(mark_holds(&m), "case {i}: the mark");
            match answer {
                Err(why) => {
                    misses[why as usize] += 1;
                    assert!(same_machine(&m, &m0) && same_position(&c.pos, &ctx0.pos) && c.path == ctx0.path, "case {i}: changed and gave up");
                    assert!(c.dice == ctx0.dice, "case {i}: rolled and gave up");
                }
                Ok(h) => {
                    hits += 1;
                    let mut gm = m0;
                    let mut gc = Ctx { pos: ctx0.pos, dice: ctx0.dice, path: ctx0.path };
                    let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                    assert_eq!(h, want, "case {i}: halt");
                    assert!(same_machine(&m, &gm), "case {i}: machine\n fast {:?}\n want {:?}", m.current(), gm.current());
                    assert!(same_position(&c.pos, &gc.pos), "case {i}: position\n fast {:?} {:?} {:?}\n want {:?} {:?} {:?}", c.pos.acting, c.pos.g, c.pos.turn, gc.pos.acting, gc.pos.g, gc.pos.turn);
                    assert!(c.path == gc.path && c.dice == gc.dice && c.dice == ctx0.dice, "case {i}: path or dice");
                    assert_eq!(h, Halt::Decision, "case {i}");
                    assert!(at_select && c.pos.g.home_playing != ctx0.pos.g.home_playing && c.pos.acting == crate::state::Acting::NONE, "case {i}");
                    assert!(m.stack.mark() == MARK_SELECT && m.current() == Some(&w.select_cur), "case {i}");
                    by_mark += (m0.stack.mark() != 0) as u32;
                    junk_acting += (ctx0.pos.acting != crate::state::Acting::NONE) as u32;
                    let (p0, p1) = (&ctx0.pos, &c.pos);
                    for s in 0..SLOTS as Slot {
                        let (Some(s0), Some(s1)) = (p0.board.state(s), p1.board.state(s)) else { continue };
                        turned += (s0.base() == STUNNED && s1.base() == PRONE) as u32;
                        stood += (s0.base() != STANDING && s1.base() == STANDING) as u32;
                        pro += (s0.has_used_pro() && !s1.has_used_pro()) as u32;
                        freed += (p0.used[s as usize] != p1.used[s as usize]) as u32;
                    }
                    weapons += (p0.g.secret_weapon_used != p1.g.secret_weapon_used) as u32;
                    let team = if p0.g.home_playing { 0 } else { TEAM_SLOTS };
                    carriers += (p0.g.options & opt::ENABLE_STALLING_CHECK != 0
                        && (team..team + TEAM_SLOTS).any(|s| has_ball(p0, s as Slot) && p0.board.state(s as Slot).is_some_and(|ps| ps.is_active())))
                        as u32;
                    assists += ((p0.g.home_additional_assists, p0.g.away_additional_assists) != (p1.g.home_additional_assists, p1.g.away_additional_assists)) as u32;
                    squares += (!p0.move_squares.as_slice().is_empty() && p1.move_squares.as_slice().is_empty()) as u32;
                }
            }
        }
        println!(
            "FASTPATH turn ends positions={n} fast={hits} ({:.1}%) | stunned turned {turned}, stood up {stood}, used-Pro cleared {pro}, per-turn skills \
             freed {freed}, secret weapons marked {weapons}, carriers judged not stalling {carriers}, assists reset {assists}, move squares cleared \
             {squares}, marked stacks {by_mark}, nobody acting with fields left behind {junk_acting}",
            100.0 * hits as f64 / n as f64
        );
        let mut ranked: Vec<(u32, usize)> = misses.iter().copied().zip(0..).filter(|m| m.0 > 0).collect();
        ranked.sort_by(|a, b| b.cmp(a));
        println!("FASTPATH turn end misses by first failed test: {ranked:?} (index = Miss as usize)");
        assert!(hits > 10_000, "{hits}");
        for (what, count) in [
            ("turned", turned),
            ("stood", stood),
            ("pro", pro),
            ("freed", freed),
            ("weapons", weapons),
            ("carriers", carriers),
            ("assists", assists),
            ("squares", squares),
            ("by_mark", by_mark),
            ("junk_acting", junk_acting),
        ] {
            assert!(count > 200, "{what}: {count}");
        }
        for why in [
            Miss::Command,
            Miss::Stack,
            Miss::WaitingStep,
            Miss::ActingPlayer,
            Miss::TargetSelection,
            Miss::TurnMode,
            Miss::GameFinished,
            Miss::Touchdown,
            Miss::NewHalf,
            Miss::Inducement,
            Miss::TurnEndPlayer,
            Miss::BlockTargets,
            Miss::Staller,
        ] {
            assert!(misses[why as usize] > 20, "{why:?}: {}", misses[why as usize]);
        }
    }

    /// Chains of commands on one game, as a search plays them: declarations, squares and ends
    /// of actions in a row, each applied by the fast paths (or the machine where they give up)
    /// to one machine and by the machine alone to another. The two stay the same after every
    /// command, the marks stay true, and most commands after the first find the stack by its
    /// mark.
    #[test]
    fn chains_of_fast_paths_equal_the_machine() {
        let w = waits();
        let mut r = Rng(0xC0FF_EE11_D15E_A5E5);
        let mut fx = Box::new(Fx::new());
        let (mut commands, mut fast_n, mut marked_n, mut generic_between) = (0u32, 0u32, 0u32, 0u32);
        let mut turn_ends = 0u32;
        let mut chain_dodges = 0u32;
        for game in 0..300u32 {
            let mut pos = Position::blank();
            pos.g.home_playing = r.below(2) == 0;
            for slot in 0..SLOTS as Slot {
                if r.below(3) == 0 {
                    continue;
                }
                let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                if pos.board.player_at(c) != NO_SLOT {
                    continue;
                }
                pos.board.set_coord(slot, c);
                let base = if r.below(6) == 0 { PRONE } else { STANDING };
                pos.board.set_state(slot, PState(base | BIT_ACTIVE));
                pos.players[slot as usize].stats = [3 + r.below(6) as i8, 3, 3, 4, 9];
            }
            // A held ball, never in an end-zone column: a touchdown ends the drive, and the
            // kick-off of this bare position (no teams) does not come back.
            let holder = r.below(SLOTS as u64) as Slot;
            let at = pos.board.coord(holder);
            if at.is_on_pitch() && at.x > 0 && at.x < FIELD_WIDTH - 1 {
                pos.g.ball = at;
                pos.g.ball_in_play = true;
            }
            // The game starts as a conversion leaves it: the bare sequence without a mark.
            let mut plain = Stack::new();
            for e in w.select_rest.entries() {
                assert!(plain.push(*e));
            }
            let mut m: Machine<Action> = Machine::at_decision(plain, w.select_cur);
            let mut c = Ctx { pos, dice: SeededDice::new(game as u64), path: Path::EMPTY };
            let mut gm = m;
            let mut gc = Ctx { pos: c.pos, dice: c.dice, path: c.path };
            for step in 0..60 {
                // The chain stays on the two waiting steps and off the dice (a roll can end the
                // turn, and this bare position has no teams to kick off with): no dodge, no
                // rush, no carrier into an end zone. Squares off the pitch, occupied squares,
                // players that stand up and players that cannot be selected stay in.
                if !matches!(m.current().map(|e| e.step), Some(StepId::InitSelecting) | Some(StepId::InitMoving)) {
                    break;
                }
                let acting = c.pos.acting.slot;
                let a = if acting == NO_SLOT && r.below(8) == 0 {
                    // The turn ends (until the half does: the kick-off of this bare position
                    // does not come back, and the chain ends there).
                    Action::new(act::END_TURN, 0, 0)
                } else if acting == NO_SLOT {
                    // Mostly a player that can be selected.
                    let team = if c.pos.g.home_playing { 0 } else { 32 };
                    let mut slot = (team + r.below(32)) as Slot;
                    let mut tries = r.below(8);
                    while tries > 0 && !c.pos.board.state(slot).is_some_and(|s| s.is_active()) {
                        slot = (team + r.below(32)) as Slot;
                        tries -= 1;
                    }
                    Action::new(act::ACTIVATE, slot as i16, PlayerAction::Move as i16)
                } else {
                    let at = c.pos.board.coord(acting);
                    let to = Coord::new(at.x.saturating_add(r.below(3) as i8 - 1), at.y.saturating_add(r.below(3) as i8 - 1));
                    // (The mover's own square is no command an agent gives.)
                    // (A dodge stays in half the time: a success is a fast path, a failure is
                    // the machine's fall, and the chain goes on where that leaves a decision.)
                    let in_zone = find_tacklezones(&c.pos, acting) != 0;
                    let rolls = to == at
                        || (in_zone && r.below(2) == 0)
                        || is_next_move_going_for_it(&c.pos)
                        || !is_next_move_possible(&c.pos, false)
                        || (c.pos.g.ball == at && (to.x <= 0 || to.x >= FIELD_WIDTH - 1));
                    let parked = m.current().map(|e| e.step) == Some(StepId::InitSelecting);
                    if rolls || r.below(if parked { 12 } else { 4 }) == 0 {
                        Action::new(act::END_PLAYER_ACTION, 0, 0)
                    } else {
                        Action { kind: act::MOVE, a: 0, b: 0, path: Path::from_slice(&[to]).unwrap() }
                    }
                };
                let marked = m.stack.mark() != 0;
                let h = match fast(&mut m, &mut c, &a) {
                    Some(h) => {
                        fast_n += 1;
                        marked_n += marked as u32;
                        turn_ends += (a.kind == act::END_TURN) as u32;
                        chain_dodges += (a.kind == act::MOVE && c.pos.acting.flag(ap::DODGING)) as u32;
                        h
                    }
                    None => {
                        generic_between += 1;
                        m.apply_generic::<R>(&mut c, a, &mut fx)
                    }
                };
                let want = gm.apply_generic::<R>(&mut gc, a, &mut fx);
                commands += 1;
                assert_eq!(h, want, "game {game} step {step}: halt");
                assert!(mark_holds(&m), "game {game} step {step}: the mark");
                assert!(same_machine(&m, &gm), "game {game} step {step}: machine");
                assert!(same_position(&c.pos, &gc.pos), "game {game} step {step}: position");
                assert!(c.path == gc.path && c.dice == gc.dice, "game {game} step {step}: path or dice");
                if h != Halt::Decision {
                    break;
                }
            }
        }
        println!(
            "FASTPATH chains commands={commands} fast={fast_n} of them with a marked stack {marked_n}, machine {generic_between}, ends of a turn \
             by a fast path {turn_ends}"
        );
        assert!(commands > 8_000 && fast_n > 5_000 && marked_n > 3_000 && generic_between > 300, "{commands} {fast_n} {marked_n} {generic_between}");
        assert!(turn_ends > 300, "{turn_ends}");
        println!("FASTPATH chains dodges by a fast path: {chain_dodges}");
        assert!(chain_dodges > 50, "{chain_dodges}");
    }
}
