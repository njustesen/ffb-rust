//! bb2025 `StepEndBlocking`: `ffb-engine/src/step/bb2025/block/step_end_blocking.rs`, the last
//! step of the Block sequence.
//!
//! Ported: the parameters (stored and consumed as the engine does) and the end of a plain BLOCK
//! action: the touchdown check, the early end (END_TURN / END_PLAYER_ACTION: the defender is
//! cleared and the EndPlayerAction sequence pushed), and the normal end (the BLOCKED states are
//! taken back, the rush flag is set for the next move, the defender and the last defender are
//! cleared and the EndPlayerAction sequence pushed).
//!
//! The same for a BLITZ, whose blitzer moves on when he has tackle zones and a move left: the
//! target selection goes, the action is BLITZ_MOVE and the Move sequence is pushed (the last
//! defender stays).
//!
//! A regular block marks the defender's unused skill that ignores the first Defender Stumbles
//! (Watch Out!) used, on his own set. A MOVE (the block of a Ball & Chain move) goes on with
//! the Move sequence when a next move is possible. After a chainsaw attack an unused skill
//! with `canPerformSecondChainsawAttack` (Maximum Carnage), with another blockable opponent
//! next to the attacker, makes the action MAXIMUM_CARNAGE and pushes a chainsaw Block (in a
//! blitz a BlitzBlock) publishing the defender. A Blood Lust follow-up move (12-25 tenth run):
//! the defender back in his old state, no defender, the action changed to the Blood Lust
//! action and the Move sequence (the dice decorations are not held).
//!
//! Every action is ended (m37: the engine has no action gate). THE_FLASHING_BLADE (12-25) marks
//! its skill used, then moves on as MOVE like a blitzer; VICIOUS_VINES (12-26) marks its
//! `canBlockOverDistance` skill used first; KICK_EM_BLOCK and KICK_EM_BLITZ (`is_kicking_downed`)
//! take the BLOCKED states back at the early end; the other actions end as a plain block does.
//!
//! Unported:
//! - (12-26: ALLOW_SECOND_BLOCK_ACTION is held: after the Ball & Chain move, an attacker with
//!   tackle zones next to a blockable opponent blocks again, see `rest`.) (A stab, a chainsaw,
//!   a vomit or a fire: no blitz moves on after it; a Frenzy block after a stab is a stab again, after a vomit, a fire or a chomp a plain
//!   block; Hit and Run is not asked after a vomit, a fire or a chomp; a chomp is no regular
//!   block, so no Watch Out! is marked, and a blitz moves on after it.)
//! - a second chainsaw attack granted as a temporary property (the engine reads the player's
//!   own skills), and a Watch Out! skill that is not the one skill with its property;
//! - `canUseVomitAfterBlock` on a skill other than Putrid Regurgitation or as a temporary
//!   property;
//!
//! Putrid Regurgitation (unused): asked after a regular block of a BLOCK-kind action
//! (`is_block_action`) with a blockable opponent next to the attacker (the step waits); used,
//! the action is PUTRID_REGURGITATION_BLOCK, the target selection goes and a Block sequence that
//! publishes its defender follows; a blitzer who moves on moves as PUTRID_REGURGITATION_MOVE.
//! The three Putrid Regurgitation actions and MAXIMUM_CARNAGE end as a plain block does.
//!
//! Pile Driver (12-26): a MOVING attacker with `canFoulAfterBlock`, after a regular block of a
//! defender who was not down, with a knocked-down player left (the filtered list) and no Blitz
//! turn, is asked after Hit and Run (a player choice, the step waits); a chosen player makes
//! the action FOUL and pushes the Pile Driver sequence (`seqs::pile_driver`) with him as the
//! target; nobody chosen, the block ends as without the skill.
//!
//! Hit and Run: asked on a regular block or a stab (the step waits); used, the answer becomes
//! "no" and the step waits under the HitAndRun step it pushes (`push_self`), then runs again.
//! - an attacker with the property `forceSecondBlock` and without the skill Frenzy.
//!
//! Frenzy (unused in this activation): the rush flag is set; a defender who was pushed, can
//! be blocked and stands next to the attacker, who has tackle zones and a move left, is
//! blocked again: Frenzy is marked used and the Block sequence (with the step's
//! ALLOW_SECOND_BLOCK_ACTION published) or, in a blitz, the BlitzBlock sequence with `publish_defender` is pushed.
//!
//! Not carried, so written nowhere: the multi-block targets and the dice decorations of the
//! field model (both cleared here).
//!
//! A MULTIPLE_BLOCK (the end of the multiple block, `steps::multi_block`) ends as a plain block
//! does: no Frenzy block follows it, and the knocked-down players it keeps are the targets it
//! hit (TARGET_PLAYER_ID of each evaluated block, `targets_regular_multi_block`), as no old
//! defender state reaches it.
//!
//! Payload: three flags, the old defender state (`PlayerState` id, 0 = none), the Blood Lust
//! action (discriminant + 1) and one packed word. Of the three player lists the knocked-down
//! players are held as a set (`knocked_set`; m37: the engine keeps a list, but asks only
//! whether it is empty and offers its players in the Pile Driver choice, whose answers are a
//! set: no die and no report reads its order or a repeated player): up to seven players, slot + 1
//! in seven bits each (m37 r11; a block knocks down its attacker and defenders, three at most:
//! an eighth is a class-a `Recv::Unknown`). (The defender of each
//! INJURY_RESULT the fast core made, which is consumed; filtered on the normal path as the
//! engine does.) The set takes 50 bits: the first two words' bits 1 to 15, bits 6 to 15 of the
//! Blood Lust word, the flags' bits 14 and 15 and `Entry::phase`. And the players hit, up to two, next to
//! `defender_pushed` (a third cannot come: a debug assertion). An INJURY_RESULT of another kind is
//! `Recv::Unknown`.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::MOVING;
use crate::rules::{act, Action};
use crate::moves::{has_move_left, is_next_move_going_for_it, is_next_move_possible};
use crate::reroll::mark_skill_used;
use crate::select::change_player_action_held;
use crate::props::prop;
use crate::pstate::{PState, BLOCKED, STANDING};
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// Bit 0 of each of the first three words: `end_turn`, `end_player_action`, `defender_pushed`.
/// Bits 1 to 15 of the first two: the first 30 bits of `knocked_down_players` ([`knocked_set`]);
/// bits 1 to 14 of the third: `targets_regular_multi_block` (up to two, slot + 1 in seven bits
/// each, the first lowest; `FieldKind::PlayerRun`).
pub const END_TURN: usize = 0;
pub const END_PLAYER_ACTION: usize = 1;
pub const DEFENDER_PUSHED: usize = 2;
/// The word of the players hit.
pub const HITS: usize = DEFENDER_PUSHED;
/// The bit-0 flag of the three words.
pub const F_SET: i16 = 1;
pub const OLD_DEFENDER_STATE: usize = 3;
/// `bloodlust_action`: discriminant + 1, 0 = none, in bits 0 to 5 ([`bloodlust_action`]); bits
/// 6 to 15 hold raw bits 30 to 39 of the knocked-down set.
pub const BLOODLUST_ACTION: usize = 4;
/// The flags (bits 0 to 13); bits 14 and 15 hold raw bits 40 and 41 of the knocked-down set.
pub const FLAGS: usize = 5;

pub const F_USING_STAB: i16 = 1 << 0;
pub const F_USING_CHAINSAW: i16 = 1 << 1;
pub const F_USING_VOMIT: i16 = 1 << 2;
pub const F_USING_BREATHE_FIRE: i16 = 1 << 3;
pub const F_USING_CHOMP: i16 = 1 << 4;
pub const F_ALLOW_SECOND_BLOCK_ACTION: i16 = 1 << 5;
pub const F_ADD_BLOCK_DIE_HANDLED: i16 = 1 << 6;
pub const F_CHECK_FORGO: i16 = 1 << 7;
const KINDS: i16 = F_USING_STAB | F_USING_CHAINSAW | F_USING_VOMIT | F_USING_BREATHE_FIRE | F_USING_CHOMP;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", END_TURN, 0),
    Field::bit("endPlayerAction", END_PLAYER_ACTION, 0),
    Field::bit("defenderPushed", DEFENDER_PUSHED, 0),
    // `knocked_down_players`: a set of up to seven players (`put_knocked_set`).
    Field::new("playerIds", END_TURN, FieldKind::KnockedSet, 0),
    // `targets_regular_multi_block`: up to two players.
    Field::new("playerIdsHit", HITS, FieldKind::PlayerRun(1), 0),
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::new("playerAction", BLOODLUST_ACTION, FieldKind::PlayerAction, 0).plus_one().packed(0, 6),
    Field::bit("usingStab", FLAGS, 0),
    Field::bit("usingChainsaw", FLAGS, 1),
    Field::bit("usingVomit", FLAGS, 2),
    Field::bit("usingBreatheFire", FLAGS, 3),
    Field::bit("usingChomp", FLAGS, 4),
    Field::bit("allowSecondBlockAction", FLAGS, 5),
    Field::bit("addBlockDieHandled", FLAGS, 6),
    Field::bit("checkForgo", FLAGS, 7),
    // The three answers: unset 0, false 1, true 2.
    Field::flag("usingPileDriver", FLAGS).plus_one().packed(8, 2),
    Field::flag("usingHitAndRun", FLAGS).plus_one().packed(10, 2),
    Field::flag("usingPutridRegurgitation", FLAGS).plus_one().packed(12, 2),
];
pub const UNSET: &[&str] = &["playerId"];

/// The players hit (slot + 1 each, 0 = no player), in the list's order.
fn hits(e: &Entry) -> [u8; 2] {
    let w = e.p[HITS] as u16;
    [(w >> 1 & 0x7f) as u8, (w >> 8 & 0x7f) as u8]
}

/// The 50 bits the knocked-down set is stored in: bits 0 to 14 at bits 1 to 15 of the first
/// word, 15 to 29 at bits 1 to 15 of the second, 30 to 39 at bits 6 to 15 of
/// [`BLOODLUST_ACTION`], 40 and 41 at bits 14 and 15 of [`FLAGS`], 42 to 49 in `Entry::phase`.
const fn knocked_raw(e: &Entry) -> u64 {
    (e.p[0] as u16 >> 1) as u64
        | ((e.p[1] as u16 >> 1) as u64) << 15
        | ((e.p[BLOODLUST_ACTION] as u16 >> 6) as u64) << 30
        | ((e.p[FLAGS] as u16 >> 14) as u64) << 40
        | (e.phase as u64) << 42
}

fn put_knocked_raw(e: &mut Entry, v: u64) {
    e.p[0] = (e.p[0] as u16 & 1 | ((v & 0x7fff) as u16) << 1) as i16;
    e.p[1] = (e.p[1] as u16 & 1 | ((v >> 15 & 0x7fff) as u16) << 1) as i16;
    e.p[BLOODLUST_ACTION] = (e.p[BLOODLUST_ACTION] as u16 & 0x3f | ((v >> 30 & 0x3ff) as u16) << 6) as i16;
    e.p[FLAGS] = (e.p[FLAGS] as u16 & 0x3fff | ((v >> 40 & 3) as u16) << 14) as i16;
    e.phase = (v >> 42 & 0xff) as u8;
}

/// (m37 r11) The set is held as up to [`KNOCKED_MAX`] players, slot + 1 in seven bits each
/// (raw bits 7·i to 7·i + 6, 0 = none, the lowest slot first): any slot of either team. The
/// players a block knocks down are its attacker and its defenders (two in a multiple block), so
/// a block's set has at most three; seven is the 49 of the 50 bits. (Until r11: a bit for each
/// team slot below 20 and two entries for higher ones, which refused a third player in team slot
/// 20 or up.)
pub const KNOCKED_MAX: u32 = 7;
const _: () = assert!(KNOCKED_MAX * 7 <= 50 && SLOTS < 128);

/// The knocked-down players, a set of slots (bit = slot). (The engine keeps a list; it asks
/// only whether it is empty and offers its players in the Pile Driver choice, so neither its
/// order nor a repeated player changes anything.)
pub const fn knocked_set(e: &Entry) -> u64 {
    let raw = knocked_raw(e);
    let mut v = 0u64;
    let mut i = 0;
    while i < KNOCKED_MAX {
        let code = (raw >> (7 * i) & 0x7f) as u32;
        if code != 0 {
            v |= 1 << (code - 1);
        }
        i += 1;
    }
    v
}

/// Writes the knocked-down set ([`knocked_set`], a set of slots); the other bits of its words
/// stay. `false` (nothing written): more than [`KNOCKED_MAX`] players (class a: a block knocks
/// down three at most).
pub fn put_knocked_set(e: &mut Entry, slots: u64) -> bool {
    if slots.count_ones() > KNOCKED_MAX {
        return false;
    }
    let mut raw = 0u64;
    let mut rest = slots;
    let mut n = 0;
    while rest != 0 {
        let s = rest.trailing_zeros() as u64;
        rest &= rest - 1;
        raw |= (s + 1) << (7 * n);
        n += 1;
    }
    put_knocked_raw(e, raw);
    true
}

const _: () = assert!(PlayerAction::COUNT < 64);

/// `bloodlust_action` (discriminant + 1, 0 = none; six bits).
const fn bloodlust_action(e: &Entry) -> i16 {
    e.p[BLOODLUST_ACTION] & 0x3f
}

/// The players the Pile Driver choice offers (the engine's PlayerChoice of mode PILE_DRIVER:
/// the knocked-down players), a set of slots. Read by the legal list.
pub(crate) fn pile_driver_candidates(e: &Entry) -> u64 {
    knocked_set(e)
}

/// A flag of bit 0 of a list word.
fn bit0(e: &Entry, at: usize) -> bool {
    e.p[at] & F_SET != 0
}

fn set_bit0(e: &mut Entry, at: usize, v: bool) {
    e.p[at] = e.p[at] & !F_SET | v as i16;
}

fn flag(e: &Entry, bit: i16) -> bool {
    e.p[FLAGS] & bit != 0
}

fn set_flag(e: &mut Entry, bit: i16, v: bool) {
    if v {
        e.p[FLAGS] |= bit;
    } else {
        e.p[FLAGS] &= !bit;
    }
}

/// `remove_player_block_states`: every BLOCKED player stands again; the defender returns to a
/// prone or stunned old state.
pub fn remove_player_block_states(pos: &mut Position, old_defender_state: PState) {
    let defender = pos.g.defender;
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        let Some(state) = pos.board.state(slot) else { continue };
        if state.base() != BLOCKED {
            continue;
        }
        let base = if slot == defender && old_defender_state.is_prone_or_stunned() { old_defender_state.base() } else { STANDING };
        pos.board.set_state(slot, state.change_base(base));
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    run(ctx, e, fx, NO_SLOT)
}

/// `execute_step`; `pile_target` the Pile Driver target of the command this run answers
/// (`NO_SLOT` without one: the engine's `targetPlayerId` is read only in that run).
fn run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, pile_target: Slot) -> Flow {
    // `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let attacker = pos.acting.slot;
    let is_blitz = pos.acting.action == Some(PlayerAction::Blitz);
    // (A MOVE: the block of a Ball & Chain move, and SECURE_THE_BALL that of a Ball & Chain
    // player securing the ball, which ends as a plain block does; CHAINSAW: the chainsaw action.)
    // (m37) The engine has no action gate: every action ends by the same code, whose action
    // tests are those below (BLITZ moves on, MOVE goes on, THE_FLASHING_BLADE, the chainsaw and
    // Putrid Regurgitation ones, a kicking-downed action at the early end). Any action is ended
    // here as it is there (KICK_EM_BLITZ, STAND_UP_BLITZ, FURIOUS_OUTBURST, ... as a plain block).
    // (Class a) A block has an acting player (InitBlocking, the Ball & Chain move and the
    // multiple block all run for one): without one a debug assertion, and the action ends.
    if attacker == NO_SLOT {
        debug_assert!(false, "EndBlocking without an acting player");
        pos.g.defender = NO_SLOT;
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: bit0(e, END_TURN), check_forgo: flag(e, F_CHECK_FORGO) },
        );
        return Flow::Next;
    }
    // VICIOUS_VINES (12-26): `markSkillUsed(canBlockOverDistance)`, the property's skill
    // (`skill_id_with_property`: the one skill that has it), after the Watch Out! mark.
    let vines_skill = if pos.acting.action == Some(PlayerAction::ViciousVines) {
        crate::reroll::only_skill_with(pos, attacker, prop::CAN_BLOCK_OVER_DISTANCE).flatten()
    } else {
        None
    };
    let regular_block = e.p[FLAGS] & KINDS == 0;
    let using_stab = flag(e, F_USING_STAB);
    let using_chainsaw = flag(e, F_USING_CHAINSAW);
    // PV_BLITZ_ENDS_ACTIVATION is on: a vomit ends a blitz too.
    let using_vomit = flag(e, F_USING_VOMIT);
    let defender = pos.g.defender;
    // A regular block: the defender's unused skill that ignores the first Defender Stumbles
    // (Watch Out!) is marked used, on his own set.
    let mut stumbles_skill = None;
    if regular_block && defender != NO_SLOT && pos.has_unused_prop(defender, prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK) {
        match crate::reroll::only_skill_with(pos, defender, prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK) {
            Some(Some(s)) if !pos.used[defender as usize].has(s) => stumbles_skill = Some(s),
            // (m37 r5, class a) `has_unused_prop` found the one skill unused (bb2025 grants the
            // property for no time; two such skills are `only_skill_with`'s assertion).
            _ => {
                #[cfg(not(test))]
                debug_assert!(false, "EndBlocking: the Watch Out! skill undecided");
                return Flow::Unported;
            }
        }
    }
    // Every refusal of `rest` comes before it changes anything; this mark is made where the
    // engine makes it, before them, so it is taken back on a refusal.
    if let Some(s) = stumbles_skill {
        pos.used[defender as usize].insert(s);
    }
    let vines_before = (pos.acting.used_skills, pos.used[attacker as usize]);
    if let Some(s) = vines_skill {
        mark_skill_used(pos, attacker, s);
    }
    let flow = rest(ctx, e, fx, is_blitz, regular_block, using_stab, using_chainsaw, using_vomit, pile_target);
    if flow == Flow::Unported {
        if vines_skill.is_some() {
            (ctx.pos.acting.used_skills, ctx.pos.used[attacker as usize]) = vines_before;
        }
        if let Some(s) = stumbles_skill {
            ctx.pos.used[defender as usize].remove(s);
        }
    }
    flow
}

/// `execute_step` from the touchdown check on.
#[allow(clippy::too_many_arguments)]
fn rest<D: Dice>(
    ctx: &mut Ctx<D>,
    e: &mut Entry,
    fx: &mut Fx,
    is_blitz: bool,
    regular_block: bool,
    using_stab: bool,
    using_chainsaw: bool,
    using_vomit: bool,
    pile_target: Slot,
) -> Flow {
    let pos = &mut ctx.pos;
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    let end_turn = bit0(e, END_TURN) || check_touchdown(pos);
    if end_turn || bit0(e, END_PLAYER_ACTION) {
        set_bit0(e, END_TURN, end_turn);
        // A Kick 'em action (`is_kicking_downed`, 12-26) takes the BLOCKED states back here.
        if matches!(pos.acting.action, Some(PlayerAction::KickEmBlock | PlayerAction::KickEmBlitz)) && e.p[OLD_DEFENDER_STATE] != 0 {
            remove_player_block_states(pos, crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]));
        }
        pos.g.defender = NO_SLOT;
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn, check_forgo: flag(e, F_CHECK_FORGO) },
        );
        return Flow::Next;
    }
    // Blood Lust: the defender back in his old state, no defender, the action the player
    // changed to and the Move sequence (without the Blood Lust action). The dice decorations
    // are not held.
    if pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && bloodlust_action(e) != 0 {
        let action = PlayerAction::from_u8((bloodlust_action(e) - 1) as u8);
        if e.p[OLD_DEFENDER_STATE] != 0 && defender != NO_SLOT {
            pos.board.set_state(defender, crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]));
        }
        pos.g.defender = NO_SLOT;
        change_player_action_held(pos, &mut ctx.dice, attacker, action, false);
        seqs::move_(
            fx,
            &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: crate::geom::Coord::NONE, bloodlust_action: None },
        );
        return Flow::Next;
    }
    // Every block kind is held (a chomp is only "not a regular block" here).
    let allow_second_block = flag(e, F_ALLOW_SECOND_BLOCK_ACTION);
    // The second chainsaw attack (`canPerformSecondChainsawAttack`) is read from the player's
    // own set, without temporary grants (`UtilCards::has_unused_skill_with_property`).
    let second_chainsaw = if using_chainsaw {
        let p = &pos.players[attacker as usize];
        // (m37 r5, class a) bb2025 grants temporary properties only by Incorporeal
        // (ignoreTacklezonesWhenMoving) and Baleful Hex (hasToMissTurn): a debug assertion,
        // refused.
        let granted = p.temp_props().has(prop::CAN_PERFORM_SECOND_CHAINSAW_ATTACK);
        #[cfg(not(test))]
        debug_assert!(!granted, "EndBlocking: a temporary canPerformSecondChainsawAttack");
        if granted {
            return Flow::Unported;
        }
        pos.has_unused_prop(attacker, prop::CAN_PERFORM_SECOND_CHAINSAW_ATTACK)
    } else {
        false
    };
    // (m37, class b) The strength Horns or Dauntless lifted goes back: when the acting player
    // used the skill with `addStrengthOnBlitz` or `canRollToMatchOpponentsStrength` (the first
    // skill with the property, `isSkillUsed` of the activation), the strength is his own with
    // modifiers again (step_end_blocking.rs :370-394).
    let mut lifted_used = false;
    for pr in [prop::ADD_STRENGTH_ON_BLITZ, prop::CAN_ROLL_TO_MATCH_OPPONENTS_STRENGTH] {
        if pos.players[attacker as usize].has_prop(pr) {
            if let Some(s) = crate::reroll::only_skill_with(pos, attacker, pr).flatten() {
                lifted_used |= pos.acting.used_skills.has(s);
            }
        }
    }
    // (Written after the refusals below; nothing between reads the strength.)
    let p = &pos.players[attacker as usize];
    let fouls_after_block = p.has_prop(prop::CAN_FOUL_AFTER_BLOCK);
    // The Flashing Blade: the skill with `canStabAndMoveAfterwards` is marked used before the
    // blade moves on (`skill_id_with_property`: the one skill that has it).
    let flashes_blade = pos.acting.action == Some(PlayerAction::TheFlashingBlade);
    let blade_skill = if flashes_blade {
        crate::reroll::only_skill_with(pos, attacker, prop::CAN_STAB_AND_MOVE_AFTERWARDS).flatten()
    } else {
        None
    };
    let p = &pos.players[attacker as usize];
    // Putrid Regurgitation (`canUseVomitAfterBlock`, the skill the engine names by the property:
    // only Putrid Regurgitation itself is taken), unused in the activation and by the player.
    // (m37 r5, class a) Putrid Regurgitation is the one skill with the property in every
    // edition's lists, and bb2025 grants temporary properties only by Incorporeal and Baleful
    // Hex: a debug assertion, refused.
    let vomit_after = p.has_prop(prop::CAN_USE_VOMIT_AFTER_BLOCK);
    let vomit_elsewhere = vomit_after && (!p.has_skill(SkillId::PutridRegurgitation) || p.temp_props().has(prop::CAN_USE_VOMIT_AFTER_BLOCK));
    #[cfg(not(test))]
    debug_assert!(!vomit_elsewhere, "EndBlocking: canUseVomitAfterBlock without Putrid Regurgitation's own");
    if vomit_elsewhere {
        return Flow::Unported;
    }
    let putrid_unused = vomit_after
        && !pos.used[attacker as usize].has(SkillId::PutridRegurgitation)
        && !pos.acting.used_skills.has(SkillId::PutridRegurgitation);
    // Hit and Run, worked out before anything changes (nothing below changes what it reads):
    // asked, or used.
    let mut hit_and_run_asks = false;
    let mut hit_and_run_moves = false;
    if p.has_prop(prop::CAN_MOVE_AFTER_BLOCK) {
        match e.p[FLAGS] >> 10 & 3 {
            // Declined, or the step is back after the move.
            1 => {}
            // Asked (and used) on a regular block or a stab only.
            0 | 2 if !(regular_block || using_stab) || !can_move_after_block(pos, attacker) => {}
            0 => hit_and_run_asks = true,
            _ => hit_and_run_moves = true,
        }
    }
    // The engine finds the skill that forces a second block by the property lists of all
    // editions: only Frenzy itself is taken.
    // (m37 r5, class a) Frenzy is the one skill with `forceSecondBlock` in every edition's
    // lists (the Frenzied Rush enhancement grants the skill itself), and bb2025 grants
    // temporary properties only by Incorporeal and Baleful Hex: a debug assertion, refused.
    let frenzy = p.has_skill(SkillId::Frenzy);
    let frenzy_elsewhere = p.has_prop(prop::FORCE_SECOND_BLOCK) != frenzy;
    #[cfg(not(test))]
    debug_assert!(!frenzy_elsewhere, "EndBlocking: forceSecondBlock without Frenzy");
    if frenzy_elsewhere {
        return Flow::Unported;
    }
    if lifted_used {
        pos.acting.strength = pos.players[attacker as usize].stats[stat::ST] as i16;
    }
    // The attacker's state as it is before the BLOCKED states are taken back.
    let attacker_state = pos.board.state(attacker).unwrap_or(PState(0));
    let attacker_tacklezones = attacker_state.has_tacklezones();
    // An unused Frenzy: the rush flag is set, and a defender who was pushed, can be blocked
    // and stands next to an attacker with tackle zones and a move left is blocked again.
    if frenzy && !pos.used[attacker as usize].has(SkillId::Frenzy) &&!pos.acting.used_skills.has(SkillId::Frenzy) {
        pos.acting.set_flag(ap::GOES_FOR_IT, true);
        let again = defender != NO_SLOT
            && pos.board.state(defender).is_some_and(|s| s.can_be_blocked())
            && pos.board.coord(attacker).is_some()
            && pos.board.coord(defender).is_some()
            && pos.board.coord(attacker).is_adjacent(pos.board.coord(defender))
            && attacker_tacklezones
            && bit0(e, DEFENDER_PUSHED)
            && pos.acting.action != Some(PlayerAction::MultipleBlock)
            && has_move_left(pos, false);
        if again {
            // (The dice decorations of an added block die are not carried.)
            mark_skill_used(pos, attacker, SkillId::Frenzy);
            // The second block carries the stab of the first (`using_stab`).
            let k = if using_stab { seqs::kinds::STAB } else { 0 };
            if is_blitz {
                seqs::blitz_block_with_kinds(fx, &seqs::BlitzBlockParams { block_defender: defender, publish_defender: true }, k);
            } else {
                seqs::block_with_kinds(fx, &seqs::BlockParams { block_defender: defender }, k);
                fx.publish(ParamKey::AllowSecondBlockAction, allow_second_block as i32);
            }
            return Flow::Next;
        }
    }
    if e.p[OLD_DEFENDER_STATE] != 0 {
        remove_player_block_states(pos, crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]));
    }
    let rush = is_next_move_going_for_it(pos);
    pos.acting.set_flag(ap::GOES_FOR_IT, rush);
    filter_knocked(pos, e, attacker);
    // Pile Driver (`canFoulAfterBlock`): a MOVING attacker with the property, after a regular
    // block of a defender who was not down (an old defender state is always held here), with a
    // knocked-down player left and no Blitz turn; else the answer is "no".
    let old_state_down =
        e.p[OLD_DEFENDER_STATE] != 0 && crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]).is_prone_or_stunned();
    let can_pile_drive = fouls_after_block
        && attacker_state.base() == MOVING
        && (e.p[OLD_DEFENDER_STATE] == 0 || (regular_block && !old_state_down))
        && knocked_set(e) != 0
        && pos.g.turn_mode != crate::enums::TurnMode::Blitz;
    let pile = if can_pile_drive { e.p[FLAGS] >> 8 & 3 } else { 1 };
    // Putrid Regurgitation: "no" unless a BLOCK-kind
    // action (`is_block_action`) made a regular block and a blockable opponent stands next to
    // the attacker (the block states are taken back by now); else asked, or answered.
    let block_action = matches!(
        pos.acting.action,
        Some(PlayerAction::Block)
            | Some(PlayerAction::ViciousVines)
            | Some(PlayerAction::BreatheFire)
            | Some(PlayerAction::Chainsaw)
            | Some(PlayerAction::Stab)
            | Some(PlayerAction::ProjectileVomit)
            | Some(PlayerAction::Chomp)
    );
    let can_use_putrid = block_action
        && regular_block
        && putrid_unused
        && pos.board.coord(attacker).is_some()
        && other_blockable_opponent(pos, attacker, NO_SLOT);
    let putrid = if can_use_putrid { e.p[FLAGS] >> 12 & 3 } else { 1 };
    e.p[FLAGS] = (e.p[FLAGS] & !(3 << 8) & !(3 << 12)) | (pile << 8) | (putrid << 12);
    if putrid == 0 {
        // The Putrid Regurgitation question (a skill-use dialog, the timer running).
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
        }
        return Flow::Continue;
    }
    if putrid == 2 {
        // Used: the action PUTRID_REGURGITATION_BLOCK, no target selection, and a Block sequence
        // that publishes its defender (the game's defender stays).
        let jumping = pos.acting.flag(ap::JUMPING);
        change_player_action_held(pos, &mut ctx.dice, attacker, PlayerAction::PutridRegurgitationBlock, jumping);
        pos.target = None;
        seqs::block_publishing_defender(fx, 0);
        return Flow::Next;
    }
    e.p[FLAGS] &= !(3 << 10);
    if hit_and_run_asks {
        // The Hit and Run question (a skill-use dialog, the timer running).
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
        }
        return Flow::Continue;
    }
    if hit_and_run_moves {
        // Used: the answer becomes "no", and this step waits under the HitAndRun step.
        e.p[FLAGS] |= 1 << 10;
        fx.push(&[Entry::new(StepId::HitAndRun)]);
        fx.push_self();
        return Flow::Next;
    }
    e.p[FLAGS] |= 1 << 10;
    if pile == 0 {
        // The Pile Driver question (a player choice among the knocked-down players:
        // the Pile Driver dialog, the timer running).
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PILE_DRIVER, false);
        }
        return Flow::Continue;
    }
    // (m37, class a) "Used" is set only by the CLIENT_PILE_DRIVER command naming a target, whose
    // run reaches here with it (the questions before it are answered by then, and "used" ends the
    // step); without one it is a debug assertion and goes on as "no".
    debug_assert!(pile != 2 || pile_target != NO_SLOT, "EndBlocking: Pile Driver used without a target");
    if pile == 2 && pile_target != NO_SLOT {
        // Used: the action is FOUL and the Pile Driver sequence fouls the target. (The dice
        // decorations are not held; the fouls count is a record for the host carry, F17.2 W2.)
        let jumping = pos.acting.flag(ap::JUMPING);
        change_player_action_held(pos, &mut ctx.dice, attacker, PlayerAction::Foul, jumping);
        if D::RECORDS {
            use crate::report::{stat, Rep, Res};
            ctx.dice.report(Rep::Res(Res::Add { slot: attacker, stat: stat::FOULS, n: 1 }));
        }
        seqs::pile_driver(fx, pile_target);
        return Flow::Next;
    }
    if let Some(s) = blade_skill {
        mark_skill_used(pos, attacker, s);
    }
    // A blitzer who can still move moves on (not after a stab or a vomit, `can_move_on`), and so
    // does the Flashing Blade (after its stab): the selection goes, the action is BLITZ_MOVE (the
    // blade: MOVE) and the Move sequence follows. The last defender stays.
    let next_move_possible = is_next_move_possible(pos, false);
    let can_move_on = !using_stab && !using_chainsaw && !using_vomit && !flag(e, F_USING_BREATHE_FIRE);
    if (is_blitz && can_move_on || flashes_blade) && attacker_tacklezones && next_move_possible {
        pos.g.defender = NO_SLOT;
        pos.target = None;
        let jumping = pos.acting.flag(ap::JUMPING);
        // An unused Putrid Regurgitation makes it PUTRID_REGURGITATION_MOVE.
        let next = if flashes_blade {
            PlayerAction::Move
        } else if putrid_unused {
            PlayerAction::PutridRegurgitationMove
        } else {
            PlayerAction::BlitzMove
        };
        change_player_action_held(pos, &mut ctx.dice, attacker, next, jumping);
        if flashes_blade {
            let _ = crate::moves::update_move_squares(pos, jumping);
        }
        seqs::move_(
            fx,
            &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: crate::geom::Coord::NONE, bloodlust_action: None },
        );
        return Flow::Next;
    }
    // A Ball & Chain move goes on after its block (the move squares are redone first).
    if pos.acting.action == Some(PlayerAction::Move) && next_move_possible {
        let jumping = pos.acting.flag(ap::JUMPING);
        let _ = crate::moves::update_move_squares(pos, jumping);
        seqs::move_(
            fx,
            &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: crate::geom::Coord::NONE, bloodlust_action: None },
        );
        return Flow::Next;
    }
    // ALLOW_SECOND_BLOCK_ACTION (12-26): an attacker with tackle zones next to a blockable
    // opponent blocks again: not blocked yet, the skill that forces a second block (only Frenzy
    // is held) unused again, no defender, a Block sequence that publishes its defender (with
    // the chainsaw of the first). The dice decorations are not held.
    if allow_second_block && attacker_tacklezones && other_blockable_opponent(pos, attacker, NO_SLOT) {
        pos.g.defender = NO_SLOT;
        pos.acting.set_flag(ap::HAS_BLOCKED, false);
        if frenzy {
            pos.acting.used_skills.remove(SkillId::Frenzy);
            if crate::reroll::tracked(SkillId::Frenzy) {
                pos.used[attacker as usize].remove(SkillId::Frenzy);
            }
        }
        seqs::block_publishing_defender(fx, if using_chainsaw { seqs::kinds::CHAINSAW } else { 0 });
        return Flow::Next;
    }
    // The second chainsaw attack: another blockable opponent next to the attacker, who has
    // tackle zones, in a blitz with a move left, a chainsaw action, or a rooted blitz.
    let blitz_with_move_left = is_blitz && next_move_possible;
    let rooted = pos.board.state(attacker).is_some_and(|s| s.is_rooted());
    if second_chainsaw
        && attacker_tacklezones
        && (blitz_with_move_left || pos.acting.action == Some(PlayerAction::Chainsaw) || (is_blitz && rooted))
        && other_blockable_opponent(pos, attacker, defender)
    {
        pos.g.defender = NO_SLOT;
        pos.g.last_defender = defender;
        change_player_action_held(pos, &mut ctx.dice, attacker, PlayerAction::MaximumCarnage, false);
        if is_blitz {
            seqs::blitz_block(fx, &seqs::BlitzBlockParams { block_defender: NO_SLOT, publish_defender: true });
        } else {
            seqs::block_publishing_defender(fx, seqs::kinds::CHAINSAW);
        }
        return Flow::Next;
    }
    pos.g.defender = NO_SLOT;
    pos.g.last_defender = NO_SLOT;
    seqs::end_player_action(fx, &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: false, check_forgo: false });
    Flow::Next
}

/// `find_adjacent_blockable_players` of the other team next to the attacker holds a player
/// other than `defender` (`has_valid_other_opponent`).
fn other_blockable_opponent(pos: &Position, attacker: Slot, defender: Slot) -> bool {
    let opponents_home = !pos.g.home_playing;
    for c in pos.board.coord(attacker).neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || s == defender || is_home_slot(s) != opponents_home {
            continue;
        }
        if pos.board.state(s).is_some_and(|st| st.can_be_blocked()) {
            return true;
        }
    }
    false
}

/// `can_move_after_block` for an attacker with the property, on a regular block or a stab (the
/// only block kinds `start` holds): he is MOVING
/// and not pinned, and a square next to him is free with no player of the other team next to
/// it (whatever that player's state).
fn can_move_after_block(pos: &Position, attacker: Slot) -> bool {
    let state = pos.board.state(attacker).unwrap_or(PState(0));
    let at = pos.board.coord(attacker);
    if state.base() != MOVING || state.is_pinned() || !at.is_some() {
        return false;
    }
    let opponents_home = !pos.g.home_playing;
    for c in at.neighbours() {
        if !c.is_on_pitch() || pos.board.player_at(c) != NO_SLOT {
            continue;
        }
        let mut free = true;
        for n in c.neighbours() {
            if !n.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(n);
            if s != NO_SLOT && is_home_slot(s) == opponents_home {
                free = false;
                break;
            }
        }
        if free {
            return true;
        }
    }
    false
}

/// The filter of the knocked-down players on the normal path (after the BLOCKED states are
/// taken back): a player stays when he is of the other team, prone or stunned and next to the
/// attacker, and an old defender state is held or he is one of the players hit.
fn filter_knocked(pos: &Position, e: &mut Entry, attacker: Slot) {
    let mut rest = knocked_set(e);
    if rest == 0 {
        return;
    }
    let all = rest;
    let at = pos.board.coord(attacker);
    let old_held = e.p[OLD_DEFENDER_STATE] != 0;
    let hit = hits(e);
    let mut kept = 0u64;
    while rest != 0 {
        let bit = rest.trailing_zeros();
        rest &= rest - 1;
        let s = bit as Slot;
        let v = s + 1;
        let held = old_held || hit[0] == v || hit[1] == v;
        let stays = held
            && at.is_some()
            && is_home_slot(s) != pos.g.home_playing
            && pos.board.state(s).is_some_and(|st| st.is_prone_or_stunned())
            && pos.board.coord(s).is_some()
            && pos.board.coord(s).is_adjacent(at);
        if stays {
            kept |= 1 << bit;
        }
    }
    // A subset of a held set: it is held too.
    debug_assert!(kept & !all == 0);
    let _held = put_knocked_set(e, kept);
    debug_assert!(_held);
}

/// `handle_command`: the Pile Driver choice; CLIENT_USE_SKILL for the Hit and Run question, declined or used. (The
/// engine takes the answer by the skill's property; only the skill itself is taken here.) The
/// step then runs again from its start, as in the engine.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let attacker = ctx.pos.acting.slot;
    // CLIENT_PILE_DRIVER (`SelectPlayer`): a player is the target and the answer "yes", nobody
    // the answer "no" (`usePileDriver = isProvided(targetPlayerId)`).
    if a.kind == act::SELECT_PLAYER || a.kind == act::SELECT_NONE {
        let target = if a.kind == act::SELECT_PLAYER { a.a } else { -1 };
        if target >= SLOTS as i16 {
            return Flow::Unported;
        }
        let before = *e;
        e.p[FLAGS] = (e.p[FLAGS] & !(3 << 8)) | (if target >= 0 { 2 } else { 1 }) << 8;
        let flow = run(ctx, e, fx, if target >= 0 { target as Slot } else { NO_SLOT });
        if flow == Flow::Unported {
            *e = before;
        }
        return flow;
    }
    // The answer's place: Hit and Run (`canMoveAfterBlock`) or Putrid Regurgitation
    // (`canUseVomitAfterBlock`).
    let (skill, property, shift) = if a.b == SkillId::PutridRegurgitation as i16 {
        (SkillId::PutridRegurgitation, prop::CAN_USE_VOMIT_AFTER_BLOCK, 12)
    } else {
        (SkillId::HitAndRun, prop::CAN_MOVE_AFTER_BLOCK, 10)
    };
    if a.kind != act::USE_SKILL
        || a.b != skill as i16
        || !matches!(a.a, 0 | 1)
        || attacker == NO_SLOT
        || !ctx.pos.players[attacker as usize].has_skill(skill)
        || !ctx.pos.players[attacker as usize].has_prop(property)
    {
        return Flow::Unported;
    }
    let before = *e;
    e.p[FLAGS] = (e.p[FLAGS] & !(3 << shift)) | ((1 + a.a) << shift);
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let on = p.v != 0;
    match p.key {
        ParamKey::EndTurn => set_bit0(e, END_TURN, on),
        ParamKey::CheckForgo => set_flag(e, F_CHECK_FORGO, on),
        ParamKey::EndPlayerAction => set_bit0(e, END_PLAYER_ACTION, on),
        ParamKey::DefenderPushed => set_bit0(e, DEFENDER_PUSHED, on),
        // (m37, class a) The publisher (blood_lust.rs) sends NONE or an action; another value is
        // a debug assertion (off in the unit tests, whose interest probe sends every value) and
        // held as none.
        ParamKey::BloodLustAction => {
            let ok = p.v >= -1 && p.v < PlayerAction::COUNT as i32;
            #[cfg(not(test))]
            debug_assert!(ok, "EndBlocking: BLOOD_LUST_ACTION {}", p.v);
            let v = if ok { p.v as i16 + 1 } else { 0 };
            e.p[BLOODLUST_ACTION] = e.p[BLOODLUST_ACTION] & !0x3f | v;
        }
        ParamKey::UsingStab => set_flag(e, F_USING_STAB, on),
        ParamKey::UsingChainsaw => set_flag(e, F_USING_CHAINSAW, on),
        ParamKey::UsingVomit => set_flag(e, F_USING_VOMIT, on),
        ParamKey::UsingBreatheFire => set_flag(e, F_USING_BREATHE_FIRE, on),
        ParamKey::UsingChomp => set_flag(e, F_USING_CHOMP, on),
        ParamKey::AllowSecondBlockAction => {
            set_flag(e, F_ALLOW_SECOND_BLOCK_ACTION, on);
            return Recv::Pass;
        }
        // `Some(state)`: a state with id 0 would read as none here.
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) if w != 0 => e.p[OLD_DEFENDER_STATE] = w,
            _ => return Recv::Unknown,
        },
        // The defender of the result joins the knocked-down players. Only a result the fast
        // core made is held.
        ParamKey::InjuryResult => {
            let Some(injury) = crate::injury::Injury::unpack(p.v) else { return Recv::Unknown };
            if injury.defender == NO_SLOT {
                return Recv::Consumed;
            }
            // (m37 r11, class a) An eighth player cannot come: the players a block knocks down
            // are its attacker and defenders (three at most, `KNOCKED_MAX`). A debug assertion
            // (off in the unit tests).
            let in_set = (injury.defender as usize) < SLOTS && put_knocked_set(e, knocked_set(e) | 1 << injury.defender);
            if !in_set {
                #[cfg(not(test))]
                debug_assert!(false, "EndBlocking: more than KNOCKED_MAX knocked-down players");
                return Recv::Unknown;
            }
        }
        // The fast core's own key (`apothecary::share`): no step below this one holds the
        // result of an Apothecary step above it, because this step consumed its INJURY_RESULT.
        ParamKey::InjuryResultShared => {}
        // A player joins the players hit (a third is not held).
        ParamKey::TargetPlayerId => {
            if p.v != NO_PLAYER as i32 {
                // (m37, class a) The publishers send a player of the pitch or none; another
                // value is a debug assertion (off in the unit tests) and taken as none.
                if !(0..SLOTS as i32).contains(&p.v) {
                    #[cfg(not(test))]
                    debug_assert!(false, "EndBlocking: TARGET_PLAYER_ID {}", p.v);
                    return Recv::Consumed;
                }
                let v = p.v as u16 + 1;
                let w = e.p[HITS] as u16;
                if w >> 1 & 0x7f == 0 {
                    e.p[HITS] = (w | v << 1) as i16;
                } else if w >> 8 & 0x7f == 0 {
                    e.p[HITS] = (w | v << 8) as i16;
                } else {
                    // (m37 round 4, class a) A third cannot come: TARGET_PLAYER_ID reaches an
                    // EndBlocking only from `BlockRollMultiple::next_step`, once for each roll of
                    // a multiple block (two at most), and a multiple block ends in its own
                    // EndBlocking (no Frenzy block follows it). A debug assertion (off in the
                    // unit tests); the third is dropped.
                    #[cfg(not(test))]
                    debug_assert!(false, "EndBlocking: a third player hit");
                }
            }
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{BIT_ACTIVE, MOVING, PRONE};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const DEF: Slot = 40;
    const OLD: u32 = STANDING | BIT_ACTIVE;

    /// A set of slots.
    fn slots(players: &[Slot]) -> u64 {
        players.iter().fold(0, |v, s| v | 1 << s)
    }

    /// Writes the knocked-down set of these players.
    fn set_knocked(e: &mut Entry, players: &[Slot]) {
        assert!(put_knocked_set(e, slots(players)));
    }

    /// The knocked-down players, a set of slots.
    fn knocked(e: &Entry) -> u64 {
        pile_driver_candidates(e)
    }

    /// The knocked-down set fills its words around the other fields: any seven players of any
    /// slots (team slot 20 or up included, m37 r11) are held and read back; an eighth is refused
    /// with nothing written; the flags, the Blood Lust action and the bit-0 flags keep their
    /// values.
    #[test]
    fn the_knocked_down_set_holds_any_seven_players() {
        let mut e = Entry::new(StepId::EndBlocking);
        set_bit0(&mut e, END_TURN, true);
        set_bit0(&mut e, END_PLAYER_ACTION, true);
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, PlayerAction::COUNT as i32 - 1), Recv::Consumed);
        e.p[FLAGS] |= 0x3fff;
        for a in 0..SLOTS as Slot {
            for b in a..SLOTS as Slot {
                let players = [a, b, 20, 21, 52, 63, 0];
                set_knocked(&mut e, &players);
                assert_eq!(knocked(&e), slots(&players), "{a} {b}");
                assert!(bit0(&e, END_TURN) && bit0(&e, END_PLAYER_ACTION));
                assert_eq!(bloodlust_action(&e), PlayerAction::COUNT as i16);
                assert_eq!(e.p[FLAGS] & 0x3fff, 0x3fff);
            }
        }
        // Three players in team slot 20 or up (refused until r11).
        set_knocked(&mut e, &[20, 21, 52]);
        assert_eq!(knocked(&e), slots(&[20, 21, 52]));
        let before = e;
        assert!(!put_knocked_set(&mut e, slots(&[0, 1, 2, 3, 4, 5, 6, 7])));
        assert_eq!(e, before);
        assert!(put_knocked_set(&mut e, 0));
        assert_eq!(knocked_set(&e), 0);
        assert!(bit0(&e, END_TURN) && bit0(&e, END_PLAYER_ACTION));
        assert_eq!(bloodlust_action(&e), PlayerAction::COUNT as i16);
        assert_eq!((e.p[FLAGS], e.phase), (0x3fff, 0));
    }

    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.acting.strength = 3;
        pos.players[ATT as usize].stats[stat::ST] = 3;
        pos.players[ATT as usize].stats[stat::MA] = 6;
        pos.g.defender = DEF;
        pos.g.last_defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(7, 5));
        pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::EndBlocking);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, OLD as i32), Recv::Consumed);
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, fx.pushed().to_vec())
    }

    fn end_seq(end_turn: bool, check_forgo: bool) -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        seqs::end_player_action(&mut fx, &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn, check_forgo });
        fx.pushed().to_vec()
    }

    /// `normal_block_end_pushes_end_player_action`, `normal_end_clears_defender`,
    /// `remove_block_states_restores_standing`.
    #[test]
    fn a_plain_block_ends_the_action() {
        let mut c = game();
        let mut e = step();
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(!c.pos.acting.flag(ap::GOES_FOR_IT));
        // The three skill answers are "no".
        assert_eq!(e.p[FLAGS] >> 8, 0b01_0101);
    }

    /// VICIOUS_VINES (12-26): the `canBlockOverDistance` skill is marked used, then the block
    /// ends as a plain one; KICK_EM_BLOCK's early end takes the BLOCKED states back.
    #[test]
    fn vicious_vines_and_kick_em_end_as_a_block() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::ViciousVines);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ViciousVines);
        c.pos.players[ATT as usize].set_skills(skills);
        assert!(c.pos.players[ATT as usize].has_prop(prop::CAN_BLOCK_OVER_DISTANCE));
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!((flow, pushed), (Flow::Next, end_seq(false, false)));
        assert!(c.pos.acting.used_skills.has(SkillId::ViciousVines));
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::KickEmBlock);
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::EndPlayerAction, 1), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!((flow, pushed), (Flow::Next, end_seq(false, false)));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `remove_block_states_restores_prone_defender`: a defender who was prone is prone again,
    /// another BLOCKED player stands.
    #[test]
    fn the_block_states_are_taken_back() {
        let mut c = game();
        c.pos.board.set_coord(41, Coord::new(9, 9));
        c.pos.board.set_state(41, PState(BLOCKED));
        remove_player_block_states(&mut c.pos, PState(PRONE));
        assert_eq!(c.pos.board.state(DEF), Some(PState(PRONE | BIT_ACTIVE)));
        assert_eq!(c.pos.board.state(41), Some(PState(STANDING)));
        assert_eq!(c.pos.board.state(ATT), Some(PState(MOVING | BIT_ACTIVE)));
    }

    /// `end_turn_pushes_end_player_action_with_end_turn`, `end_player_action_clears_defender`:
    /// the defender stays BLOCKED, the last defender stays.
    #[test]
    fn the_early_end_keeps_the_block_states() {
        for (key, end_turn) in [(ParamKey::EndTurn, true), (ParamKey::EndPlayerAction, false)] {
            let mut c = game();
            let mut e = step();
            assert_eq!(give(&mut e, key, 1), Recv::Consumed);
            assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, end_seq(end_turn, true));
            assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, DEF));
            assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
        }
    }

    /// `blitz_with_move_left_pushes_move`: the selection goes, the action is BLITZ_MOVE, the
    /// defender is cleared and the last defender stays. A blitzer with no move left ends his
    /// action like a blocker.
    #[test]
    fn a_blitzer_moves_on_when_he_can() {
        use crate::state::{ts, TargetSel};
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 2;
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::BlitzMove));
        assert!(c.pos.target.is_none());
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, DEF));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));

        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 8;
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Blitz));
        assert!(c.pos.target.is_some());
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT));
    }

    /// The engine step has no test of The Flashing Blade; this follows
    /// `blitz_with_move_left_pushes_move` and the engine's `flashes_blade` branch: after the
    /// stab the skill with `canStabAndMoveAfterwards` is marked used and the blade moves on as
    /// MOVE (the selection goes, the last defender stays); a stab of a STAB action ends the
    /// action; a blade without a move left ends it with the skill marked.
    #[test]
    fn the_flashing_blade_moves_on_after_its_stab() {
        use crate::state::{ts, TargetSel};
        let blade = |action: PlayerAction, current_move: i16| {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::TheFlashingBlade);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.acting.action = Some(action);
            c.pos.acting.current_move = current_move;
            c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
            let mut e = step();
            give(&mut e, ParamKey::UsingStab, 1);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            (c, pushed)
        };
        let (c, pushed) = blade(PlayerAction::TheFlashingBlade, 2);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(c.pos.acting.used_skills.has(SkillId::TheFlashingBlade));
        assert!(c.pos.target.is_none());
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, DEF));
        let (c, pushed) = blade(PlayerAction::Stab, 2);
        assert_eq!(pushed, end_seq(false, false));
        assert!(!c.pos.acting.used_skills.has(SkillId::TheFlashingBlade));
        let (c, pushed) = blade(PlayerAction::TheFlashingBlade, 8);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::TheFlashingBlade));
        assert!(c.pos.acting.used_skills.has(SkillId::TheFlashingBlade));
    }

    /// `frenzy_forces_second_block`, `frenzy_blitz_pushes_blitz_block`,
    /// `frenzy_not_forced_when_defender_not_pushed`: the pushed defender next to the attacker
    /// is blocked again and Frenzy is marked used; else the action ends as without it.
    #[test]
    fn frenzy_blocks_a_pushed_defender_again() {
        let frenzy = || {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Frenzy);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_coord(DEF, Coord::new(6, 5));
            c.pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
            c
        };
        let pushed_step = || {
            let mut e = step();
            assert_eq!(give(&mut e, ParamKey::DefenderPushed, 1), Recv::Consumed);
            e
        };
        // A block: the Block sequence on the same defender.
        let mut c = frenzy();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut pushed_step(), &mut fx), Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::block(&mut want, &seqs::BlockParams { block_defender: DEF });
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::AllowSecondBlockAction, v: 0 }));
        assert!(c.pos.acting.used_skills.has(SkillId::Frenzy));
        assert!(c.pos.acting.flag(ap::GOES_FOR_IT));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (DEF, DEF));
        // A blitz: the BlitzBlock sequence, which publishes the defender.
        let mut c = frenzy();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        let (flow, pushed) = run(&mut c, &mut pushed_step());
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::blitz_block(&mut want, &seqs::BlitzBlockParams { block_defender: DEF, publish_defender: true });
        assert_eq!(pushed, want.pushed().to_vec());
        // Not pushed, not adjacent, fallen, or Frenzy used: the action ends.
        for case in 0..4 {
            let mut c = frenzy();
            let mut e = pushed_step();
            match case {
                0 => e = step(),
                1 => c.pos.board.set_coord(DEF, Coord::new(7, 5)),
                2 => c.pos.board.set_state(DEF, PState(PRONE)),
                _ => c.pos.acting.used_skills.insert(SkillId::Frenzy),
            }
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "case {case}");
            assert_eq!(pushed, end_seq(false, false), "case {case}");
            assert_eq!(c.pos.g.defender, NO_SLOT);
        }
    }

    /// The engine's stab gates of `execute_step` (`regular_block`, `can_move_on`, the Frenzy
    /// `with_param(.., using_stab, ..)`): a STAB action with USING_STAB ends the action like a
    /// block; a stabbing blitzer does not move on; a Frenzy second block is a stab again.
    #[test]
    fn a_stab_ends_the_action_and_frenzy_stabs_again() {
        use crate::state::{ts, TargetSel};
        let stab_step = || {
            let mut e = step();
            assert_eq!(give(&mut e, ParamKey::UsingStab, 1), Recv::Consumed);
            e
        };
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Stab);
        let (flow, pushed) = run(&mut c, &mut stab_step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!(c.pos.g.defender, NO_SLOT);

        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 2;
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        let (flow, pushed) = run(&mut c, &mut stab_step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Blitz));

        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Stab);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Frenzy);
        c.pos.players[ATT as usize].set_skills(skills);
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        c.pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        let mut e = stab_step();
        assert_eq!(give(&mut e, ParamKey::DefenderPushed, 1), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::block_with_kinds(&mut want, &seqs::BlockParams { block_defender: DEF }, seqs::kinds::STAB);
        assert_eq!(pushed, want.pushed().to_vec());
    }

    /// `a_vomit_blitz_moves_on_only_before_the_switch` (the switch is on), the vomit gates of
    /// `execute_step`, and 3.2.0 `canMoveOn` (`!usingBreatheFire`): a vomit or a fire ends the
    /// action like a block, a vomiting or fire-breathing blitzer does not move on, a Frenzy block
    /// after either is a plain block.
    #[test]
    fn a_vomit_ends_the_action_and_frenzy_blocks_plainly() {
        use crate::state::{ts, TargetSel};
        for (key, action) in [(ParamKey::UsingVomit, PlayerAction::ProjectileVomit), (ParamKey::UsingBreatheFire, PlayerAction::BreatheFire)] {
            let kind_step = || {
                let mut e = step();
                assert_eq!(give(&mut e, key, 1), Recv::Consumed);
                e
            };
            let mut c = game();
            c.pos.acting.action = Some(action);
            let (flow, pushed) = run(&mut c, &mut kind_step());
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, end_seq(false, false));

            let mut c = game();
            c.pos.acting.action = Some(PlayerAction::Blitz);
            c.pos.acting.current_move = 2;
            c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
            let (flow, pushed) = run(&mut c, &mut kind_step());
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, end_seq(false, false));

            let mut c = game();
            c.pos.acting.action = Some(action);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Frenzy);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_coord(DEF, Coord::new(6, 5));
            c.pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
            let mut e = kind_step();
            assert_eq!(give(&mut e, ParamKey::DefenderPushed, 1), Recv::Consumed);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            let mut want = Box::new(Fx::new());
            seqs::block(&mut want, &seqs::BlockParams { block_defender: DEF });
            assert_eq!(pushed, want.pushed().to_vec());
        }
    }

    /// Hit and Run (`execute_step` from "Hit and Run", `handle_command` UseSkill): an attacker
    /// who is MOVING, not pinned and has a free square away from every opponent is asked; the
    /// block states are taken back by then and the knocked-down players filtered. Declined,
    /// the step runs again and ends the action. Not asked: no such square, a pinned attacker.
    #[test]
    fn hit_and_run_is_asked_and_declined() {
        let hit_and_run = || {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::HitAndRun);
            c.pos.players[ATT as usize].set_skills(skills);
            c
        };
        let decline = Action::new(act::USE_SKILL, 0, SkillId::HitAndRun as i16);
        let mut c = hit_and_run();
        let mut e = step();
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Continue);
        assert!(pushed.is_empty());
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(c.pos.g.defender, DEF);
        // Pile Driver and Putrid Regurgitation "no", Hit and Run open.
        assert_eq!(e.p[FLAGS] >> 8, 0b01_0001);
        // Another skill's answer: unported, nothing changes.
        let before = e;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::Block as i16), &mut Box::new(Fx::new())), Flow::Unported);
        assert_eq!(e, before);
        // Used: the answer becomes "no" and the HitAndRun step is pushed over this one
        // (`push_self`).
        let (mut c2, mut e2) = (hit_and_run(), step());
        assert_eq!(run(&mut c2, &mut e2).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        let used = Action::new(act::USE_SKILL, 1, SkillId::HitAndRun as i16);
        assert_eq!(command(&mut c2, &mut e2, &used, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().iter().map(|e| e.step).collect::<Vec<_>>(), vec![StepId::HitAndRun]);
        assert_eq!(e2.p[FLAGS] >> 8, 0b01_0101);
        assert_eq!(c2.pos.g.defender, DEF);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), end_seq(false, false));
        assert_eq!(e.p[FLAGS] >> 8, 0b01_0101);
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT));

        // The defender fell next to the attacker: he stays in the list. A list whose players
        // are all elsewhere (pushed into the crowd) is empty after the filter.
        let mut c = hit_and_run();
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        c.pos.board.set_state(DEF, PState(PRONE));
        let mut e = step();
        set_knocked(&mut e, &[DEF]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(knocked(&e), slots(&[DEF]));
        let mut c = hit_and_run();
        let mut e = step();
        set_knocked(&mut e, &[DEF]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(knocked(&e), 0);
        // An opponent lying next to the attacker who is not in the set stays out of it; the
        // attacker goes, the defender stays.
        let mut c = hit_and_run();
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        c.pos.board.set_state(DEF, PState(PRONE));
        c.pos.board.set_coord(41, Coord::new(5, 6));
        c.pos.board.set_state(41, PState(PRONE));
        let mut e = step();
        set_knocked(&mut e, &[ATT, DEF]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        assert_eq!(knocked(&e), slots(&[DEF]));

        // Not asked: every free square has an opponent next to it; a pinned attacker; an
        // attacker who is not MOVING.
        for case in 0..3 {
            let mut c = hit_and_run();
            match case {
                0 => {
                    c.pos.board.set_coord(ATT, Coord::new(0, 0));
                    c.pos.board.set_coord(DEF, Coord::new(1, 1));
                }
                1 => c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE | crate::pstate::BIT_ROOTED)),
                _ => c.pos.board.set_state(ATT, PState(PRONE)),
            }
            let mut e = step();
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "case {case}");
            assert_eq!(pushed, end_seq(false, false), "case {case}");
            assert_eq!(e.p[FLAGS] >> 8, 0b01_0101, "case {case}");
        }
    }

    /// `maximum_carnage_needs_the_skill_unused`: after a chainsaw attack an unused Maximum
    /// Carnage with another blockable opponent next to the attacker becomes the
    /// MAXIMUM_CARNAGE action and a chainsaw Block publishing the defender (BlitzBlock in a
    /// blitz); the defender is the last defender. Used, or no other opponent: the action ends.
    #[test]
    fn maximum_carnage_attacks_again() {
        let carnage = |action: PlayerAction| {
            let mut c = game();
            c.pos.acting.action = Some(action);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::MaximumCarnage);
            skills.insert(SkillId::Chainsaw);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_coord(41, Coord::new(4, 5));
            c.pos.board.set_state(41, PState(STANDING));
            let mut e = step();
            assert_eq!(give(&mut e, ParamKey::UsingChainsaw, 1), Recv::Consumed);
            (c, e)
        };
        let (mut c, mut e) = carnage(PlayerAction::Chainsaw);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::block_publishing_defender(&mut want, seqs::kinds::CHAINSAW);
        assert_eq!(pushed, want.pushed().to_vec());
        assert_eq!(c.pos.acting.action, Some(PlayerAction::MaximumCarnage));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, DEF));
        // A rooted blitzer: the BlitzBlock sequence.
        let (mut c, mut e) = carnage(PlayerAction::Blitz);
        c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE | crate::pstate::BIT_ROOTED));
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::blitz_block(&mut want, &seqs::BlitzBlockParams { block_defender: NO_SLOT, publish_defender: true });
        assert_eq!(pushed, want.pushed().to_vec());
        for case in 0..3 {
            let (mut c, mut e) = carnage(PlayerAction::Chainsaw);
            match case {
                0 => c.pos.used[ATT as usize].insert(SkillId::MaximumCarnage),
                1 => c.pos.board.remove_coord(41),
                _ => c.pos.acting.action = Some(PlayerAction::Block),
            }
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "case {case}");
            assert_eq!(pushed, end_seq(false, false), "case {case}");
            assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT), "case {case}");
        }
    }

    /// `execute_step` "MOVE && isNextMovePossible": the block of a Ball & Chain move goes on with
    /// the Move sequence; the defender stays. Without a move left the action ends.
    #[test]
    fn a_ball_and_chain_move_goes_on() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.current_move = 2;
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert_eq!(c.pos.g.defender, DEF);
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.current_move = 8;
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
    }

    /// The block of a Ball & Chain player who secures the ball (goblin v snotling seed 61113
    /// d103): only a MOVE goes on, so it ends as a plain block, with a move left too.
    #[test]
    fn a_ball_and_chain_secure_the_ball_block_ends() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::SecureTheBall);
        c.pos.acting.current_move = 2;
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT));
    }

    /// The block of a Ball & Chain player in the move part of another declared action
    /// (goblin v snotling seed 61085 d179: HAND_OVER_MOVE, the engine's self-play): only a MOVE
    /// goes on, so it ends as a plain block, with a move left too; the action stays.
    #[test]
    fn a_ball_and_chain_hand_over_move_block_ends() {
        for action in [PlayerAction::HandOverMove, PlayerAction::PassMove, PlayerAction::FoulMove, PlayerAction::GazeMove] {
            let mut c = game();
            c.pos.acting.action = Some(action);
            c.pos.acting.current_move = 2;
            let (flow, pushed) = run(&mut c, &mut step());
            assert_eq!(flow, Flow::Next, "{action:?}");
            assert_eq!(pushed, end_seq(false, false), "{action:?}");
            assert_eq!(c.pos.acting.action, Some(action));
            assert_eq!((c.pos.g.defender, c.pos.g.last_defender), (NO_SLOT, NO_SLOT));
        }
    }

    /// step_end_blocking.rs :370-394 (m37): a used Horns or Dauntless (the activation's used
    /// skills) puts the acting strength back to the player's own; unused, it stays.
    #[test]
    fn a_used_horns_or_dauntless_resets_the_strength() {
        for (s, used) in [(SkillId::Horns, true), (SkillId::Dauntless, true), (SkillId::Horns, false)] {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(s);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.acting.strength = 5;
            if used {
                c.pos.acting.used_skills.insert(s);
            }
            assert_eq!(run(&mut c, &mut step()), (Flow::Next, end_seq(false, false)));
            assert_eq!(c.pos.acting.strength, if used { 3 } else { 5 }, "{s:?} used {used}");
        }
    }

    /// `execute_step` "ignoresDefenderStumblesResultForFirstBlock": after a regular block the
    /// defender's unused Watch Out! is marked used on his own set; not after a stab.
    #[test]
    fn a_regular_block_spends_watch_out() {
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::WatchOut);
        c.pos.players[DEF as usize].set_skills(skills);
        assert_eq!(run(&mut c, &mut step()).0, Flow::Next);
        assert!(c.pos.used[DEF as usize].has(SkillId::WatchOut));
        let mut c = game();
        c.pos.players[DEF as usize].set_skills(skills);
        c.pos.acting.action = Some(PlayerAction::Stab);
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::UsingStab, 1), Recv::Consumed);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert!(!c.pos.used[DEF as usize].has(SkillId::WatchOut));
    }

    /// `no_putrid_regurgitation_skill_auto_declines_and_proceeds`,
    /// `putrid_regurgitation_used_pushes_the_block_and_starts_it` and the engine's question
    /// (`execute_step` "Putrid Regurgitation", `handle_command` UseSkill): a block by an attacker
    /// with an unused Putrid Regurgitation and a blockable opponent next to him asks (the
    /// block states taken back by then); declined, the action ends; used, the action is
    /// PUTRID_REGURGITATION_BLOCK, the selection goes and the Block sequence publishing its
    /// defender follows (the defender stays). Not asked: the skill spent, no opponent next to
    /// him, a blitz (no BLOCK-kind action).
    #[test]
    fn putrid_regurgitation_is_asked_used_and_declined() {
        use crate::state::{ts, TargetSel};
        let putrid = || {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::PutridRegurgitation);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_coord(41, Coord::new(4, 5));
            c.pos.board.set_state(41, PState(STANDING));
            c
        };
        // No skill: "no", the action ends.
        let mut c = game();
        let mut e = step();
        assert_eq!(run(&mut c, &mut e), (Flow::Next, end_seq(false, false)));
        assert_eq!(e.p[FLAGS] >> 12 & 3, 1);
        // Asked.
        let mut c = putrid();
        let mut e = step();
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!((flow, pushed.len()), (Flow::Continue, 0));
        assert_eq!(e.p[FLAGS] >> 8, 0b00_0001);
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
        // Declined: the action ends.
        let decline = Action::new(act::USE_SKILL, 0, SkillId::PutridRegurgitation as i16);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), end_seq(false, false));
        assert_eq!(e.p[FLAGS] >> 8, 0b01_0101);
        // Used: PUTRID_REGURGITATION_BLOCK and the Block sequence.
        let mut c = putrid();
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        let mut e = step();
        assert_eq!(run(&mut c, &mut e).0, Flow::Continue);
        let mut fx = Box::new(Fx::new());
        let used = Action::new(act::USE_SKILL, 1, SkillId::PutridRegurgitation as i16);
        assert_eq!(command(&mut c, &mut e, &used, &mut fx), Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::block_publishing_defender(&mut want, 0);
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(c.pos.acting.action, Some(PlayerAction::PutridRegurgitationBlock));
        assert!(c.pos.target.is_none());
        assert_eq!(c.pos.g.defender, DEF);
        assert_eq!(e.p[FLAGS] >> 12 & 3, 2);
        // Not asked.
        for case in 0..3 {
            let mut c = putrid();
            match case {
                0 => c.pos.acting.used_skills.insert(SkillId::PutridRegurgitation),
                1 => c.pos.board.remove_coord(41),
                _ => c.pos.acting.action = Some(PlayerAction::Blitz),
            }
            let (flow, pushed) = run(&mut c, &mut step());
            assert_eq!(flow, Flow::Next, "case {case}");
            if case < 2 {
                assert_eq!(pushed, end_seq(false, false), "case {case}");
            } else {
                // The blitzer moves on, with the skill unused as PUTRID_REGURGITATION_MOVE.
                assert_eq!(pushed[0].step, StepId::InitMoving);
                assert_eq!(c.pos.acting.action, Some(PlayerAction::PutridRegurgitationMove));
            }
        }
    }

    /// `a_blitzer_with_a_spent_putrid_regurgitation_moves_on_as_blitz_move`: an unused Putrid
    /// Regurgitation makes the blitzer move on as PUTRID_REGURGITATION_MOVE, a spent one as
    /// BLITZ_MOVE.
    #[test]
    fn a_blitzer_with_putrid_regurgitation_moves_on() {
        use crate::state::{ts, TargetSel};
        for (used, want) in [(false, PlayerAction::PutridRegurgitationMove), (true, PlayerAction::BlitzMove)] {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::PutridRegurgitation);
            c.pos.players[ATT as usize].set_skills(skills);
            if used {
                c.pos.used[ATT as usize].insert(SkillId::PutridRegurgitation);
            }
            c.pos.acting.action = Some(PlayerAction::Blitz);
            c.pos.acting.current_move = 2;
            c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
            let (flow, pushed) = run(&mut c, &mut step());
            assert_eq!((flow, pushed[0].step), (Flow::Next, StepId::InitMoving));
            assert_eq!(c.pos.acting.action, Some(want));
        }
    }

    /// The Blood Lust continuation (StepEndBlocking :338-363; no engine test of its own): the
    /// defender back in his old state, no defender, the action changed to the Blood Lust
    /// action and the Move sequence without it.
    #[test]
    fn a_blood_lust_action_moves_on() {
        let mut c = game();
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, PlayerAction::Move as i32), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::move_(&mut want, &seqs::MoveParams { move_stack_len: 0, gaze_victim: NO_SLOT, move_start: Coord::NONE, bloodlust_action: None });
        assert_eq!(pushed, want.pushed().to_vec());
        assert_eq!(c.pos.board.state(DEF), Some(PState(OLD)));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
    }

    /// `pile_driver_disabled_when_no_knocked_down_players`,
    /// `pile_driver_true_pushes_pile_driver_sequence_and_returns_early`,
    /// `select_player_empty_id_disables_pile_driver`: a Pile Driver attacker with a knocked-down
    /// opponent next to him is asked; nobody chosen ends the block, a chosen player makes the
    /// action FOUL and pushes the Pile Driver sequence on him. No knocked-down player, or a
    /// Blitz turn: not asked.
    #[test]
    fn pile_driver_fouls_a_knocked_down_player() {
        let pile = || {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::PileDriver);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.board.set_coord(41, Coord::new(6, 5));
            c.pos.board.set_state(41, PState(crate::pstate::PRONE));
            let mut e = step();
            set_knocked(&mut e, &[41]);
            (c, e)
        };
        let (mut c, mut e) = pile();
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, Vec::new()));
        assert_eq!(e.p[FLAGS] >> 8 & 3, 0);
        // nobody: the block ends (through the dispatcher, which lets the empty choice reach
        // this step: forced set, 28 hand-backs before 12-26)
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), end_seq(false, false));
        // a player: the foul
        let (mut c, mut e) = pile();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 41, 0), &mut fx), Flow::Next);
        let mut want = Box::new(Fx::new());
        seqs::pile_driver(&mut want, 41);
        assert_eq!(fx.pushed().to_vec(), want.pushed().to_vec());
        assert_eq!(want.pushed()[0].step, StepId::PileDriver);
        assert_eq!(want.pushed()[0].p[crate::steps::pile_driver::TARGET], 41);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Foul));
        // no knocked-down player, a Blitz turn: no question
        let (mut c, mut e) = pile();
        set_knocked(&mut e, &[]);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        let (mut c, mut e) = pile();
        c.pos.g.turn_mode = crate::enums::TurnMode::Blitz;
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
    }

    /// (m37) The engine has no action gate: KICK_EM_BLITZ, STAND_UP_BLITZ, FURIOUS_OUTBURST and
    /// BLITZ_MOVE end as a plain block (`normal_block_end_pushes_end_player_action`); a
    /// KICK_EM_BLITZ ending early takes the BLOCKED states back (`is_kicking_downed`).
    #[test]
    fn any_action_ends_as_a_plain_block() {
        for a in [PlayerAction::KickEmBlitz, PlayerAction::StandUpBlitz, PlayerAction::FuriousOutburst, PlayerAction::BlitzMove] {
            let mut c = game();
            c.pos.acting.action = Some(a);
            assert_eq!(run(&mut c, &mut step()), (Flow::Next, end_seq(false, false)), "{a:?}");
            assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)), "{a:?}");
        }
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::KickEmBlitz);
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(run(&mut c, &mut e).0, Flow::Next);
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
    }

    #[test]
    fn the_unported_branches_change_nothing() {
        // (Pile Driver is played since 12-26: `pile_driver_fouls_a_knocked_down_player`.)
        let mut cases: Vec<(Ctx<SeededDice>, Entry)> = Vec::new();
        // A temporary grant of the second chainsaw attack.
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Chainsaw);
        let mut temp = crate::props::PropSet::EMPTY;
        temp.add(crate::props::skill_props(SkillId::MaximumCarnage));
        c.pos.players[ATT as usize].set_temp_props(temp);
        c.pos.board.set_coord(41, Coord::new(4, 5));
        c.pos.board.set_state(41, PState(STANDING));
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::UsingChainsaw, 1), Recv::Consumed);
        cases.push((c, e));
        for (mut c, mut e) in cases {
            let before = (c.pos.g.defender, c.pos.board.state(DEF), e);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Unported);
            assert!(pushed.is_empty());
            assert_eq!((c.pos.g.defender, c.pos.board.state(DEF), e), before);
        }
    }

    /// step_end_blocking.rs final routing (`allow_second_block_action && has_valid_opponent`):
    /// with a blockable opponent next to him the attacker blocks again (not blocked yet, no
    /// defender, a Block sequence that publishes its defender); without one the block ends.
    #[test]
    fn an_allowed_second_block_blocks_again() {
        let mut c = game();
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::AllowSecondBlockAction, 1), Recv::Pass);
        assert_eq!(run(&mut c, &mut e), (Flow::Next, end_seq(false, false)));
        let mut c = game();
        c.pos.acting.set_flag(ap::HAS_BLOCKED, true);
        c.pos.board.set_coord(41, Coord::new(5, 6));
        c.pos.board.set_state(41, PState(STANDING));
        let mut e = step();
        give(&mut e, ParamKey::AllowSecondBlockAction, 1);
        let (flow, pushed) = run(&mut c, &mut e);
        let mut want = Box::new(Fx::new());
        seqs::block_publishing_defender(&mut want, 0);
        assert_eq!((flow, pushed), (Flow::Next, want.pushed().to_vec()));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert!(!c.pos.acting.flag(ap::HAS_BLOCKED));
    }

    /// The chomp gates of `execute_step` (`regular_block` holds `!using_chomp`, `can_move_on`
    /// does not): a CHOMP action ends like a block, a chomping blitzer moves on, and a chomp
    /// marks no Watch Out!.
    #[test]
    fn a_chomp_ends_the_action_and_a_chomping_blitzer_moves_on() {
        use crate::state::{ts, TargetSel};
        let chomp_step = || {
            let mut e = step();
            assert_eq!(give(&mut e, ParamKey::UsingChomp, 1), Recv::Consumed);
            e
        };
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Chomp);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::WatchOut);
        c.pos.players[DEF as usize].set_skills(skills);
        let (flow, pushed) = run(&mut c, &mut chomp_step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert!(!c.pos.used[DEF as usize].has(SkillId::WatchOut));

        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.acting.current_move = 2;
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW });
        let (flow, pushed) = run(&mut c, &mut chomp_step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::BlitzMove));
    }

    /// `set_parameter` / `consumes_parameter`.
    #[test]
    fn the_parameters_are_consumed_as_in_the_engine() {
        let mut e = Entry::new(StepId::EndBlocking);
        assert_eq!(e.p, [0; 6]);
        assert_eq!(give(&mut e, ParamKey::DefenderPushed, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, -1), Recv::Consumed);
        assert_eq!(e.p, [0, 0, 1, 0, 0, 0]);
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, NO_PLAYER as i32), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::InjuryResult, 0), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::OldDefenderState, 0), Recv::Unknown);
        assert_eq!(give(&mut e, ParamKey::NrOfDice, 2), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::StartingPushbackSquare, 2), Recv::Pass);
        assert_eq!(e.p, [0, 0, 1, 0, 0, 0]);
        // INJURY_RESULT: the defender joins the knocked-down players; consumed.
        let injury = crate::injury::Injury {
            defender: DEF,
            mode: crate::enums::ApothecaryMode::Defender,
            ..crate::injury::Injury::FALL
        };
        assert_eq!(give(&mut e, ParamKey::InjuryResult, injury.pack()), Recv::Consumed);
        // DEF (slot 40): the first seven-bit entry, 41, at bits 1 to 7 of the first word (m37 r11).
        assert_eq!(e.p, [41 << 1, 0, 1, 0, 0, 0]);
        // More players join, the same one again too (a set: held once), up to seven.
        let other = crate::injury::Injury { defender: ATT, ..injury };
        for _ in 0..3 {
            assert_eq!(give(&mut e, ParamKey::InjuryResult, other.pack()), Recv::Consumed);
        }
        assert_eq!(knocked(&e), slots(&[DEF, ATT]));
        for s in [2, 3, 4, 41] {
            let more = crate::injury::Injury { defender: s, ..injury };
            assert_eq!(give(&mut e, ParamKey::InjuryResult, more.pack()), Recv::Consumed);
        }
        assert_eq!(knocked(&e), slots(&[DEF, ATT, 2, 3, 4, 41]));
        // The flags of bit 0 stay apart from the set.
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Consumed);
        assert!(bit0(&e, END_TURN) && !bit0(&e, END_PLAYER_ACTION) && bit0(&e, DEFENDER_PUSHED));
        assert_eq!(knocked(&e), slots(&[DEF, ATT, 2, 3, 4, 41]));
        // A player in team slot 20 or up is held as any other (Riotous Rookies, stars after a
        // full roster); an eighth player is not (class a).
        let far = crate::injury::Injury { defender: 32 + 20, ..injury };
        assert_eq!(give(&mut e, ParamKey::InjuryResult, far.pack()), Recv::Consumed);
        assert_eq!(knocked(&e), slots(&[DEF, ATT, 2, 3, 4, 41, 52]));
        let before = e;
        let far = crate::injury::Injury { defender: 25, ..injury };
        assert_eq!(give(&mut e, ParamKey::InjuryResult, far.pack()), Recv::Unknown);
        assert_eq!(e, before);
        // TARGET_PLAYER_ID: the player joins the players hit (consumed), next to
        // `defender_pushed`; a third (which cannot come: class a) is dropped.
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 41), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 40), Recv::Consumed);
        assert_eq!(hits(&e), [42, 41]);
        assert!(bit0(&e, DEFENDER_PUSHED));
        let before = e;
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 39), Recv::Consumed);
        assert_eq!(e, before);
    }

    /// step_end_blocking.rs: `targets_regular_multi_block` keeps a knocked-down target of a
    /// multiple block without an old defender state; no Frenzy block follows a multiple block
    /// (`player_action != Some(PlayerAction::MultipleBlock)`).
    #[test]
    fn a_multiple_block_keeps_the_targets_it_hit_and_blocks_no_second_time() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::MultipleBlock);
        c.pos.board.set_state(DEF, PState(PRONE | BIT_ACTIVE));
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        let other = DEF + 1;
        c.pos.board.set_coord(other, Coord::new(6, 6));
        c.pos.board.set_state(other, PState(PRONE | BIT_ACTIVE));
        let mut e = Entry::new(StepId::EndBlocking);
        for s in [DEF, other] {
            let injury = crate::injury::Injury { defender: s, mode: crate::enums::ApothecaryMode::Defender, ..crate::injury::Injury::FALL };
            assert_eq!(give(&mut e, ParamKey::InjuryResult, injury.pack()), Recv::Consumed);
        }
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, DEF as i32), Recv::Consumed);
        filter_knocked(&c.pos, &mut e, ATT);
        assert_eq!(knocked(&e), slots(&[DEF]));
        // Frenzy, a pushed defender who can be blocked next to the attacker: no second block.
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::MultipleBlock);
        c.pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        c.pos.board.set_coord(DEF, Coord::new(6, 5));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Frenzy);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut e = Entry::new(StepId::EndBlocking);
        set_bit0(&mut e, DEFENDER_PUSHED, true);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
    }
}
