//! bb2025 `StepEndSelecting`: `ffb-engine/src/step/bb2025/shared/step_end_selecting.rs`, the
//! last step of the Select sequence: it pushes the sequence of what was selected.
//!
//! Ported: the end of the turn or of the action (the EndPlayerAction sequence); the dispatch
//! of MOVE and of the other actions that open the Move sequence (FOUL_MOVE, PASS_MOVE,
//! THROW_TEAM_MATE_MOVE, KICK_TEAM_MATE_MOVE, HAND_OVER_MOVE, GAZE, GAZE_MOVE, PUNT_MOVE,
//! SECURE_THE_BALL), with the path and its start or without; a pinned MOVE (the Select
//! sequence again for a player that can gaze, else EndPlayerAction); REMOVE_CONFUSION,
//! STAND_UP, FORGO, STAND_UP_BLITZ (the blitz is used up); the blitz: BLITZ_SELECT (the
//! SelectBlitzTarget sequence), BLITZ_MOVE and KICK_EM_BLITZ (the BlitzMove sequence with the
//! path and its start) and BLITZ (the BlitzBlock sequence with the defender); the Blood Lust
//! arm for the moving actions; WISDOM_OF_THE_WHITE_DWARF (the Select sequence with the
//! persistence update, the Wisdom step over it); RAIDING_PARTY (the same Select sequence, the
//! RaidingParty sequence over it).
//!
//! m37: the action the Blood Lust dialog changed to (`bloodlust_action`, held since m37) is
//! dispatched under Blood Lust as the engine does. Refused (class c, at entry): HAIL_MARY_BOMB
//! and SQUIG_RAGE. Every other action is one the engine step panics on (class a). Clearing the
//! multi-block targets changes nothing in play (`clear_multi_block_targets`).
//!
//! Also ported: THROW_TEAM_MATE and KICK_TEAM_MATE (the ThrowTeamMate sequence, kicked for a
//! kick or a held IS_KICKED_PLAYER). The `kicked` field has no key in the engine step's JSON: it
//! lives in a bit of the end-player-action word, and a loaded entry holds false. That is the
//! engine's value whenever an entry can be loaded: the bridge loads an EndSelecting only while
//! InitSelecting is the current step (`move_start` has no key either), and IS_KICKED_PLAYER
//! reaches EndSelecting only from InitSelecting's KICK_TEAM_MATE dispatch and the scatter steps
//! after it. The bit is compared like the rest of the word (no mask), so a fast entry that
//! holds it where the engine's JSON cannot show it is a difference, not a silent pass.
//!
//! Also ported: the dispatch of BLOCK (the Block sequence, with the defender InitSelecting
//! published). The defender has no payload word: it is kept in `Entry::phase` as slot + 1
//! (0 = none), and `blockDefenderId` stays in `UNSET`: the bridge loads it into the phase itself
//! (`runner::end_selecting_defender`) and compares it, for a step between InitSelecting and
//! EndSelecting that waits after a block declared with its defender (an Animal Savagery roll).
//!
//! Payload: end turn, end player action with the gaze victim (the Move and BlitzMove sequences
//! get it with the parameters; Blood Lust forgets it for a GAZE), the action to dispatch, the
//! move word, the number of dice (stored and never read, as in the engine), check forgo. The
//! other fields of the engine step without a word have their parameters taken (consumed); the
//! fast core publishes them with the value the field already has only (m37: a debug assertion
//! checks it, and a value out of a word's range is a debug assertion too).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::is_moving;
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::{Field, FieldKind, NONE, NO_PLAYER};

/// Bit 0: `end_turn`. Bits 1 to 7: `target_player_id` (the keg's target, TARGET_PLAYER_ID),
/// slot + 1 (0 = none).
pub const END_TURN: usize = 0;
const F_END_TURN: i16 = 1;
const KEG_TARGET_SHIFT: u8 = 1;
const KEG_TARGET_MASK: i16 = 0x7f << KEG_TARGET_SHIFT;

/// Bits 8 to 14 of the END_TURN word: `bloodlust_action` (BLOOD_LUST_ACTION, the JSON's
/// `playerAction`), the `PlayerAction` discriminant + 1, 0 = none (m37).
const BLOODLUST_SHIFT: u8 = 8;
const BLOODLUST_MASK: i16 = 0x7f << BLOODLUST_SHIFT;

/// `bloodlust_action`.
fn bloodlust_of(e: &Entry) -> Option<PlayerAction> {
    let w = (e.p[END_TURN] & BLOODLUST_MASK) >> BLOODLUST_SHIFT;
    if w >= 1 && w as usize <= PlayerAction::COUNT {
        Some(PlayerAction::from_u8((w - 1) as u8))
    } else {
        None
    }
}

/// `target_player_id`, `NO_SLOT` for none.
fn keg_target_of(e: &Entry) -> Slot {
    match (e.p[END_TURN] & KEG_TARGET_MASK) >> KEG_TARGET_SHIFT {
        0 => NO_SLOT,
        w => (w - 1) as Slot,
    }
}
/// Bit 0: `end_player_action`. Bit 1: `kicked` (IS_KICKED_PLAYER; the engine step's JSON has
/// no key for it, so a loaded entry holds false). Bits 8 to 14: `gaze_victim_id`, slot + 1
/// (0 = none).
pub const END_PLAYER_ACTION: usize = 1;
const F_END_PLAYER_ACTION: i16 = 1;
const F_KICKED: i16 = 1 << 1;
const GAZE_SHIFT: u8 = 8;
const GAZE_MASK: i16 = 0x7f << GAZE_SHIFT;

/// `gaze_victim_id`, `NO_SLOT` for none.
fn gaze_victim_of(e: &Entry) -> Slot {
    match (e.p[END_PLAYER_ACTION] & GAZE_MASK) >> GAZE_SHIFT {
        0 => NO_SLOT,
        w => (w - 1) as Slot,
    }
}

fn set_gaze_victim(e: &mut Entry, victim: Slot) {
    let w = if victim == NO_SLOT { 0 } else { victim as i16 + 1 };
    e.p[END_PLAYER_ACTION] = e.p[END_PLAYER_ACTION] & !GAZE_MASK | w << GAZE_SHIFT;
}
/// Bits 0 to 6: `dispatch_player_action`, 0 = none, else the `PlayerAction` discriminant + 1,
/// so that an entry a sequence builds (all words 0) holds none. Bits 7 to 10: `nr_of_dice`
/// (two's complement; stored and never read, as in the engine). Bits 11 to 15: the five block
/// kinds `using_stab` (unset and false are the same bit), `using_chainsaw`, `using_vomit`,
/// `using_breathe_fire`, `using_chomp` (`seqs::kinds` shifted by [`KINDS_SHIFT`]).
pub const DISPATCH: usize = 2;
const DISPATCH_MASK: i16 = 0x7f;
const DICE_SHIFT: u8 = 7;
const DICE_MASK: i16 = 0xf << DICE_SHIFT;
pub const KINDS_SHIFT: u8 = 11;

/// The block kinds the step holds (`seqs::kinds`).
fn kinds_of(e: &Entry) -> u8 {
    (e.p[DISPATCH] as u16 >> KINDS_SHIFT) as u8 & 0x1f
}

fn set_kind(e: &mut Entry, k: u8, on: bool) {
    let bit = ((k as u16) << KINDS_SHIFT) as i16;
    if on {
        e.p[DISPATCH] |= bit;
    } else {
        e.p[DISPATCH] &= !bit;
    }
}
/// Bit 0: the step holds a move stack (the squares are `Ctx::path`). The bits above:
/// `move_start`, 0 = none, else the pitch square's index + 1. The engine step's JSON has no
/// key for `move_start`; the bridge loads it from the step's unsaved fields (m34).
pub const MOVE: usize = 3;
/// `target_coordinate`: `Coord::pack` + 1, 0 = none.
pub const TARGET: usize = 4;
/// Bit 0: `check_forgo`. Bits 1 to 7: `thrown_player_id`, slot + 1 (0 = none).
pub const CHECK_FORGO: usize = 5;

const HAS_MOVE_STACK: i16 = 1;
const F_CHECK_FORGO: i16 = 1;
const THROWN_SHIFT: u8 = 1;
const THROWN_MASK: i16 = 0x7f << THROWN_SHIFT;

/// `foul_defender_id` as slot + 1 in bits 8 to 14 of the CHECK_FORGO word.
const FOULED_SHIFT: u8 = 8;
const FOULED_MASK: i16 = 0x7f << FOULED_SHIFT;

/// `foul_defender_id`, `NO_SLOT` for none.
fn fouled_of(e: &Entry) -> Slot {
    match (e.p[CHECK_FORGO] & FOULED_MASK) >> FOULED_SHIFT {
        0 => NO_SLOT,
        w => (w - 1) as Slot,
    }
}

/// `thrown_player_id`, `NO_SLOT` for none.
fn thrown_of(e: &Entry) -> Slot {
    match (e.p[CHECK_FORGO] & THROWN_MASK) >> THROWN_SHIFT {
        0 => NO_SLOT,
        w => (w - 1) as Slot,
    }
}

/// The JSON names of `PlayerAction` (`ffb-model` `PlayerAction::name`), each at its
/// discriminant + 1; index 0 is no action.
pub const DISPATCH_NAMES: &[&str] = &[
    "",
    "move",
    "block",
    "blitz",
    "blitzMove",
    "blitzSelect",
    "handOver",
    "handOverMove",
    "pass",
    "passMove",
    "foul",
    "foulMove",
    "standUp",
    "throwTeamMate",
    "throwTeamMateMove",
    "removeConfusion",
    "gaze",
    "gazeSelect",
    "gazeMove",
    "multipleBlock",
    "hailMaryPass",
    "dumpOff",
    "standUpBlitz",
    "throwBomb",
    "hailMaryBomb",
    "swoop",
    "kickTeamMateMove",
    "kickTeamMate",
    "treacherous",
    "wisdomOfTheWhiteDwarf",
    "throwKey",
    "raidingParty",
    "maximumCarnage",
    "lookIntoMyEyes",
    "balefulHex",
    "allYouCanEat",
    "putridRegurgitationMove",
    "putridRegurgitationBlitz",
    "putridRegurgitationBlock",
    "kickEmBlock",
    "kickEmBlitz",
    "blackInk",
    "catchOfTheDay",
    "thenIStartedBlastin",
    "theFlashingBlade",
    "viciousVines",
    "furiousOutburst",
    "secureTheBall",
    "breatheFire",
    "chainsaw",
    "stab",
    "projectileVomit",
    "autoGazeZoat",
    "forgo",
    "incorporeal",
    "chomp",
    "punt",
    "puntMove",
    "squigRage",
];

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", END_TURN, 0),
    Field::new("targetPlayerId", END_TURN, FieldKind::Player, 0).plus_one().packed(KEG_TARGET_SHIFT, 7),
    Field::new("playerAction", END_TURN, FieldKind::Names(DISPATCH_NAMES), 0).packed(BLOODLUST_SHIFT, 7),
    Field::bit("endPlayerAction", END_PLAYER_ACTION, 0),
    Field::new("gazeVictimId", END_PLAYER_ACTION, FieldKind::Player, 0).plus_one().packed(GAZE_SHIFT, 7),
    Field::new("dispatchPlayerAction", DISPATCH, FieldKind::Names(DISPATCH_NAMES), 0).packed(0, 7),
    Field::new("nrOfDice", DISPATCH, FieldKind::Int, 0).packed(DICE_SHIFT, 4),
    Field::bit("usingStab", DISPATCH, KINDS_SHIFT),
    Field::bit("usingChainsaw", DISPATCH, KINDS_SHIFT + 1),
    Field::bit("usingVomit", DISPATCH, KINDS_SHIFT + 2),
    Field::bit("usingBreatheFire", DISPATCH, KINDS_SHIFT + 3),
    Field::bit("usingChomp", DISPATCH, KINDS_SHIFT + 4),
    Field::new("moveStack", MOVE, FieldKind::NonEmpty, 0),
    Field::new("targetCoordinate", TARGET, FieldKind::Coord, 0).plus_one(),
    Field::bit("checkForgo", CHECK_FORGO, 0),
    Field::new("thrownPlayerId", CHECK_FORGO, FieldKind::Player, 0).plus_one().packed(THROWN_SHIFT, 7),
    Field::new("foulDefenderId", CHECK_FORGO, FieldKind::Player, 0).plus_one().packed(FOULED_SHIFT, 7),
];
pub const UNSET: &[&str] = &[
    "blockDefenderId",
    "hailMaryPass",
    "kickedPlayerId",
    "selectedBlockTargets",
];

/// The payload word of a dispatch action (the tests' builder, this crate's and the bridge's;
/// production writes the word through `init_selecting::dispatch_word`).
pub const fn dispatch_word(a: Option<PlayerAction>) -> i16 {
    match a {
        Some(a) => a as i16 + 1,
        None => 0,
    }
}

fn dispatch_of(e: &Entry) -> Option<PlayerAction> {
    let w = e.p[DISPATCH] & DISPATCH_MASK;
    if w >= 1 && w as usize <= PlayerAction::COUNT {
        Some(PlayerAction::from_u8((w - 1) as u8))
    } else {
        None
    }
}

fn move_start_of(e: &Entry) -> Coord {
    let code = e.p[MOVE] >> 1;
    if code > 0 {
        Coord::from_index(code as usize - 1)
    } else {
        Coord::NONE
    }
}

/// The block targets of a MULTIPLE_BLOCK dispatch (`multi_block` pair), held above bit 0 of the
/// MOVE word.
pub fn multi_block_targets(e: &Entry) -> i16 {
    ((e.p[MOVE] as u16) >> 1) as i16
}

/// `FieldModel::clear_multi_block_targets` (m37, class a): it unmarks the players of the
/// field model's `multi_block_targets` list and empties the list and its two coordinate sets.
/// In the engine that list is filled by `FieldModel::add_multi_block_target` only, which no
/// engine step calls (its one caller is a unit test of `server_util_player.rs`), and the two
/// coordinate sets are filled by that function only; so the clear changes nothing in play. A
/// stab mark Furious Outburst set (`step_first_move_furious_outburst.rs`, straight on the state,
/// not in the list) stays, as in the engine. Nothing to do.
#[inline]
fn clear_multi_block_targets(_pos: &Position) {}

/// `UtilPlayer::can_gaze` (BB2025): the player's skill with `inflictsConfusion` (Hypnotic Gaze
/// is the only one, in every edition) is not marked used on the player, and the player is
/// active. A property granted without a skill does not count.
fn can_gaze(pos: &Position, slot: Slot) -> bool {
    let p = &pos.players[slot as usize];
    p.has_skill(SkillId::HypnoticGaze)
        && !pos.used[slot as usize].has(SkillId::HypnoticGaze)
        && pos.board.state(slot).is_some_and(|ps| ps.is_active())
}

/// The EndPlayerAction sequence of a dispatch (`end_params`).
fn end_action(fx: &mut Fx) -> Flow {
    let params = seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn: false, check_forgo: false };
    seqs::end_player_action(fx, &params);
    Flow::Next
}

/// The EndPlayerAction parameters of the end of the turn or of the action.
fn end_params(e: &Entry) -> seqs::EndPlayerActionParams {
    seqs::EndPlayerActionParams {
        feeding_allowed: true,
        end_player_action: true,
        end_turn: e.p[END_TURN] & F_END_TURN != 0,
        check_forgo: e.p[CHECK_FORGO] & F_CHECK_FORGO != 0,
    }
}

/// The Move parameters: with `with_param` the path (its length; the squares are `path`), the
/// gaze victim and the path's start, else none. The ball and chain re-roll setting and the
/// Blood Lust action are never held: none.
fn move_params(e: &Entry, path: &crate::geom::Path, with_param: bool) -> seqs::MoveParams {
    let has_stack = with_param && e.p[MOVE] & HAS_MOVE_STACK != 0;
    seqs::MoveParams {
        move_stack_len: if has_stack { path.len() } else { 0 },
        gaze_victim: if with_param { gaze_victim_of(e) } else { NO_SLOT },
        move_start: if with_param { move_start_of(e) } else { Coord::NONE },
        bloodlust_action: None,
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    if e.p[END_TURN] & F_END_TURN != 0 || e.p[END_PLAYER_ACTION] & F_END_PLAYER_ACTION != 0 {
        clear_multi_block_targets(&ctx.pos);
        seqs::end_player_action(fx, &end_params(e));
        return Flow::Next;
    }
    let dispatch = dispatch_of(e);
    if ctx.pos.acting.flag(ap::SUFFERING_BLOOD_LUST) {
        // The action the Blood Lust dialog changed to (m37): it is dispatched, with the
        // parameters only when it is not a moving action; MOVE changes the player action first
        // (not jumping).
        if let Some(bl) = bloodlust_of(e) {
            if bl == PlayerAction::Move {
                let pos = &mut ctx.pos;
                let slot = pos.acting.slot;
                if slot != NO_SLOT {
                    crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::Move, false);
                }
            }
            return dispatch_player_action(ctx, e, fx, bl, !is_moving(bl));
        }
        // Without one the step dispatches its own action with the parameters, or the acting
        // player's without.
        return match dispatch {
            // BLITZ: the player action changes to it first. GAZE: the gaze victim is forgotten.
            Some(dpa) => {
                if dpa == PlayerAction::Blitz {
                    let pos = &mut ctx.pos;
                    let slot = pos.acting.slot;
                    if slot != NO_SLOT {
                        let jumping = pos.acting.flag(ap::JUMPING);
                        crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::Blitz, jumping);
                    }
                } else if dpa == PlayerAction::Gaze {
                    set_gaze_victim(e, NO_SLOT);
                }
                dispatch_player_action(ctx, e, fx, dpa, true)
            }
            None => {
                let pos = &mut ctx.pos;
                let slot = pos.acting.slot;
                if pos.acting.action.is_some_and(|a| !is_moving(a)) && slot != NO_SLOT {
                    let jumping = pos.acting.flag(ap::JUMPING);
                    crate::select::change_player_action_held(pos, &mut ctx.dice, slot, PlayerAction::Move, jumping);
                }
                let action = ctx.pos.acting.action.unwrap_or(PlayerAction::Move);
                dispatch_player_action(ctx, e, fx, action, false)
            }
        };
    }
    match dispatch {
        Some(dpa) => dispatch_player_action(ctx, e, fx, dpa, true),
        None => {
            let action = ctx.pos.acting.action.unwrap_or(PlayerAction::Move);
            dispatch_player_action(ctx, e, fx, action, false)
        }
    }
}

/// `dispatch_player_action(player_action, with_param)`.
fn dispatch_player_action<D: Dice>(ctx: &mut Ctx<D>, e: &Entry, fx: &mut Fx, action: PlayerAction, with_param: bool) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    let pinned = slot != NO_SLOT && pos.board.state(slot).is_some_and(|ps| ps.is_pinned());
    if action == PlayerAction::Move && pinned && can_gaze(pos, slot) {
        clear_multi_block_targets(pos);
        seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false });
        return Flow::Next;
    }
    match action {
        PlayerAction::Move if pinned => end_action(fx),
        PlayerAction::Move
        | PlayerAction::FoulMove
        | PlayerAction::PassMove
        | PlayerAction::ThrowTeamMateMove
        | PlayerAction::KickTeamMateMove
        | PlayerAction::HandOverMove
        | PlayerAction::Gaze
        | PlayerAction::GazeMove
        | PlayerAction::PuntMove
        | PlayerAction::SecureTheBall => {
            seqs::move_(fx, &move_params(e, &ctx.path, with_param));
            Flow::Next
        }
        PlayerAction::RemoveConfusion => {
            pos.acting.set_flag(ap::HAS_MOVED, true);
            end_action(fx)
        }
        PlayerAction::StandUp => end_action(fx),
        PlayerAction::StandUpBlitz => {
            pos.set_blitz_used(true);
            end_action(fx)
        }
        PlayerAction::BlitzSelect => {
            seqs::select_blitz_target(fx);
            Flow::Next
        }
        PlayerAction::BlitzMove | PlayerAction::KickEmBlitz => {
            let m = move_params(e, &ctx.path, with_param);
            seqs::blitz_move(
                fx,
                &seqs::BlitzMoveParams { move_stack_len: m.move_stack_len, gaze_victim: m.gaze_victim, move_start: m.move_start },
            );
            Flow::Next
        }
        // The BlitzBlock sequence and nothing else, with the defender and the block kinds.
        PlayerAction::Blitz => {
            let defender = if with_param && e.phase != 0 { (e.phase - 1) as Slot } else { NO_SLOT };
            let k = if with_param { kinds_of(e) } else { 0 };
            seqs::blitz_block_with_kinds(fx, &seqs::BlitzBlockParams { block_defender: defender, publish_defender: false }, k);
            Flow::Next
        }
        PlayerAction::Forgo => {
            pos.acting.set_flag(ap::FORGONE, true);
            end_action(fx)
        }
        // The Block sequence with the defender and the block kinds (stab, chainsaw, vomit, fire,
        // chomp).
        PlayerAction::Block => {
            let defender = if with_param && e.phase != 0 { (e.phase - 1) as Slot } else { NO_SLOT };
            let k = if with_param { kinds_of(e) } else { 0 };
            seqs::block_with_kinds(fx, &seqs::BlockParams { block_defender: defender }, k);
            Flow::Next
        }
        // The ThrowTeamMate sequence with the thrown player the step holds, kicked when the
        // step holds IS_KICKED_PLAYER or the action is the kick. The target coordinate is
        // never published to this step: none.
        PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate => {
            let thrown_player = if with_param { thrown_of(e) } else { NO_SLOT };
            let is_kicked = e.p[END_PLAYER_ACTION] & F_KICKED != 0 || action == PlayerAction::KickTeamMate;
            seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player, is_kicked });
            Flow::Next
        }
        // The Foul sequence with the fouled player and the chainsaw flag the step holds.
        PlayerAction::Foul => {
            let defender = if with_param { fouled_of(e) } else { NO_SLOT };
            let using_chainsaw = with_param && kinds_of(e) & seqs::kinds::CHAINSAW != 0;
            seqs::foul(fx, &seqs::FoulParams { defender, using_chainsaw });
            Flow::Next
        }
        // The Pass sequence with the target square the step holds. (The HAIL_MARY_BOMB opens it
        // too; its steps are not ported.)
        PlayerAction::Pass | PlayerAction::HandOver | PlayerAction::ThrowBomb | PlayerAction::HailMaryPass => {
            let target_coordinate = if with_param && e.p[TARGET] != 0 { Coord::unpack(e.p[TARGET] - 1) } else { Coord::NONE };
            seqs::pass(fx, &seqs::PassParams { target_coordinate });
            Flow::Next
        }
        PlayerAction::Punt => {
            seqs::punt(fx);
            Flow::Next
        }
        // The ThrowKeg sequence with the target the step holds.
        PlayerAction::ThrowKeg => {
            seqs::throw_keg(fx, keg_target_of(e));
            Flow::Next
        }
        // The Select sequence, then the Wisdom of the White Dwarf step over it.
        PlayerAction::WisdomOfTheWhiteDwarf => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            fx.push(&[Entry::new(crate::enums::StepId::WisdomOfTheWhiteDwarf)]);
            Flow::Next
        }
        // The Select sequence, then the RaidingParty sequence over it.
        PlayerAction::RaidingParty => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::raiding_party(fx);
            Flow::Next
        }
        // The Select sequence, then the AutoGazeZoat sequence over it, with the acting player's
        // state as its old state.
        PlayerAction::AutoGazeZoat => {
            let acting = pos.acting.slot;
            let old = if acting == NO_SLOT { None } else { pos.board.state(acting).map(|s| s.0 as i32) };
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::auto_gaze_zoat(fx, old);
            Flow::Next
        }
        // The same for BLACK_INK (12-25).
        PlayerAction::BlackInk => {
            let acting = pos.acting.slot;
            let old = if acting == NO_SLOT { None } else { pos.board.state(acting).map(|s| s.0 as i32) };
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::black_ink(fx, old);
            Flow::Next
        }
        // The Select sequence, then the BalefulHex sequence over it.
        PlayerAction::BalefulHex => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::baleful_hex(fx);
            Flow::Next
        }
        // The Select sequence, then the CatchOfTheDay sequence over it (12-26).
        PlayerAction::CatchOfTheDay => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::catch_of_the_day(fx);
            Flow::Next
        }
        // The LookIntoMyEyes sequence alone, with PUSH_SELECT: its step pushes the Select
        // sequence after the dialog (12-26).
        PlayerAction::LookIntoMyEyes => {
            seqs::look_into_my_eyes(fx);
            Flow::Next
        }
        // The Select sequence, then the ThenIStartedBlastin sequence over it.
        PlayerAction::ThenIStartedBlastin => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::then_i_started_blastin(fx);
            Flow::Next
        }
        // The MultiBlock sequence with the targets the step holds (none without the parameters)
        // and their states now: the original states the command carried, read off the board
        // (the opponents' states do not change before the dispatch).
        PlayerAction::MultipleBlock => {
            let targets = if with_param { multi_block_targets(e) } else { 0 };
            let mut states = [0i16; 2];
            for (i, w) in states.iter_mut().enumerate() {
                let t = crate::steps::multi_block::pair_slot(targets, i);
                if t == NO_SLOT {
                    continue;
                }
                if let Some(st) = pos.board.state(t) {
                    // (m37, class a) A board state holds a base up to 0x15 and the flag bits
                    // 0x100 to 0x40000 only (pstate.rs), which the word holds.
                    let word = crate::pstate::PState::to_word(st.0 as i32);
                    debug_assert!(word.is_some(), "a board state the word cannot hold: {:#x}", st.0);
                    *w = word.unwrap_or(0);
                }
            }
            seqs::multi_block(fx, targets, states);
            Flow::Next
        }
        // The Select sequence, then the Treacherous sequence over it.
        PlayerAction::Treacherous => {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            seqs::treacherous(fx);
            Flow::Next
        }
        // The FuriousOutburst sequence alone (12-26).
        PlayerAction::FuriousOutburst => {
            seqs::furious_outburst(fx);
            Flow::Next
        }
        // (m37 round 7, class a) The Pass sequence of a HAIL_MARY_BOMB: its pass steps are not
        // ported (pass_steps.rs). A legal team can field the player (a goblin Bombardier or a
        // snotling Fungus Flinga, Passing primary, learns Hail Mary Pass), but the action is
        // declared only by the GUI's HailMaryBombDeclare: no agent sends it, the engine's legal
        // actions never offer it, and no fast legal code names it (legal::DECLARABLE).
        PlayerAction::HailMaryBomb => {
            debug_assert!(false, "a HAIL_MARY_BOMB is declared only by the GUI (no legal code)");
            Flow::Unported
        }
        // (m37, class c) The Select and SquigRage sequences of SQUIG_RAGE: the skill is in no
        // roster of the data: refused at entry.
        PlayerAction::SquigRage => {
            debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
            Flow::Unported
        }
        // (m37, class a) Every other action: the engine step panics ("Unhandled player action",
        // Java's IllegalStateException), so no game reaches it. The end of the action stands in.
        _ => {
            debug_assert!(false, "EndSelecting dispatches {action:?}, which the engine does not handle");
            end_action(fx)
        }
    }
}

/// A debug assertion on a received parameter (m37). Off in the unit tests: `interest.rs` probes
/// every key with any value to find the keys a kind takes.
macro_rules! recv_assert {
    ($($t:tt)*) => {
        if !cfg!(test) {
            debug_assert!($($t)*);
        }
    };
}

/// A parameter of a field without a payload word: taken; the field keeps its value (m37,
/// class a: KICKED_PLAYER_ID and HAIL_MARY_PASS have no fast publisher, BALL_AND_CHAIN_RR_SETTING
/// is published as NONE only, `seqs::move_`).
fn unheld(unchanged: bool) -> Recv {
    recv_assert!(unchanged, "EndSelecting: a value for a field without a payload word");
    Recv::Consumed
}

/// `slot + 1` of a player-id parameter, 0 for none (m37, class a: every fast publisher sends a
/// slot or `NO_PLAYER`); anything else is taken as none.
fn player_word(v: i32) -> i16 {
    if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        recv_assert!(v == NO_PLAYER as i32, "a player id out of range: {v}");
        0
    }
}

/// `set_parameter_in_game`, before `set_param` sees the parameter: a MOVE_STACK that empties the
/// path the step holds (a failed Blood Lust's `MOVE_STACK null`) settles the discard the game
/// records as owed (`blood_lust_discards_move_stack`).
pub fn in_game(pos: &mut Position, e: &Entry, p: &Param) {
    if p.key == ParamKey::MoveStack && p.v <= 0 && e.p[MOVE] & HAS_MOVE_STACK != 0 {
        pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, false);
    }
}

/// `set_parameter` with `consumes_parameter`: every key the engine step accepts is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => e.p[END_TURN] = e.p[END_TURN] & !F_END_TURN | (p.v != 0) as i16,
        ParamKey::EndPlayerAction => {
            e.p[END_PLAYER_ACTION] = e.p[END_PLAYER_ACTION] & !F_END_PLAYER_ACTION | (p.v != 0) as i16
        }
        // `gaze_victim_id`, slot + 1 above the end of the action.
        ParamKey::GazeVictimId => {
            let w = player_word(p.v);
            set_gaze_victim(e, if w == 0 { NO_SLOT } else { (w - 1) as Slot });
        }
        ParamKey::CheckForgo => e.p[CHECK_FORGO] = e.p[CHECK_FORGO] & !F_CHECK_FORGO | (p.v != 0) as i16,
        ParamKey::ThrownPlayerId => {
            let w = player_word(p.v);
            e.p[CHECK_FORGO] = e.p[CHECK_FORGO] & !THROWN_MASK | w << THROWN_SHIFT;
        }
        ParamKey::DispatchPlayerAction => {
            // The block targets of a MULTIPLE_BLOCK share the MOVE word with the move start
            // (m37, class a: one command's parameters reach the step, and InitSelecting's
            // MULTI_BLOCK publishes no move start; the fast publishers send an action or NONE).
            let to_multi = p.v == PlayerAction::MultipleBlock as i32;
            recv_assert!(
                !((to_multi || dispatch_of(e) == Some(PlayerAction::MultipleBlock)) && e.p[MOVE] >> 1 != 0),
                "a multiple block dispatch with a move start or targets held"
            );
            if p.v >= 0 && (p.v as usize) < PlayerAction::COUNT {
                e.p[DISPATCH] = e.p[DISPATCH] & !DISPATCH_MASK | (p.v as i16 + 1);
            } else {
                recv_assert!(p.v == NONE as i32, "DISPATCH_PLAYER_ACTION {}", p.v);
                e.p[DISPATCH] &= !DISPATCH_MASK;
            }
        }
        ParamKey::MoveStack => {
            // (An emptied stack also settles the Blood Lust discard in the game: `in_game`.)
            let has = p.v > 0;
            e.p[MOVE] = (e.p[MOVE] & !HAS_MOVE_STACK) | has as i16;
        }
        // (m37, class a) The publishers (InitSelecting, InitMoving) send a square on the pitch,
        // never with a multiple block dispatch; a square off the pitch is taken as none.
        ParamKey::MoveStart => {
            let c = Coord::unpack(p.v as i16);
            recv_assert!(c.is_on_pitch() && dispatch_of(e) != Some(PlayerAction::MultipleBlock), "MOVE_START {}", p.v);
            let code = if c.is_on_pitch() { c.index() as i16 + 1 } else { 0 };
            e.p[MOVE] = (e.p[MOVE] & HAS_MOVE_STACK) | (code << 1);
        }
        // (m37, class a) The publishers send 3, 4, 7 (machine.rs) or a block's dice count
        // (-3 to 3).
        ParamKey::NrOfDice => {
            recv_assert!((-8..=7).contains(&p.v), "NR_OF_DICE {}", p.v);
            e.p[DISPATCH] = e.p[DISPATCH] & !DICE_MASK | ((p.v as i16 & 0xf) << DICE_SHIFT);
        }
        // `block_defender_id` lives in `Entry::phase` as slot + 1 (see the module text). (m37,
        // class a) Every publisher sends a slot; anything else is taken as none.
        ParamKey::BlockDefenderId => e.phase = player_word(p.v) as u8,
        // `foul_defender_id`, slot + 1 above the thrown player (the same, m37).
        ParamKey::FoulDefenderId => {
            let w = player_word(p.v);
            e.p[CHECK_FORGO] = e.p[CHECK_FORGO] & !FOULED_MASK | w << FOULED_SHIFT;
        }
        // The engine's field has no "none". (m37, class a) The publishers send a square on the
        // pitch; one off it is taken as none.
        ParamKey::TargetCoordinate => {
            let c = Coord::unpack(p.v as i16);
            recv_assert!(c.is_on_pitch(), "TARGET_COORDINATE {}", p.v);
            e.p[TARGET] = if c.is_on_pitch() { c.pack() + 1 } else { 0 };
        }
        ParamKey::TargetPlayerId => {
            let w = player_word(p.v);
            e.p[END_TURN] = e.p[END_TURN] & !KEG_TARGET_MASK | w << KEG_TARGET_SHIFT;
        }
        ParamKey::KickedPlayerId => return unheld(p.v == NO_PLAYER as i32),
        // USING_STAB false makes the engine's unset field `false`, which dispatches the same.
        ParamKey::UsingStab => set_kind(e, seqs::kinds::STAB, p.v != 0),
        ParamKey::UsingChainsaw => set_kind(e, seqs::kinds::CHAINSAW, p.v != 0),
        ParamKey::UsingVomit => set_kind(e, seqs::kinds::VOMIT, p.v != 0),
        ParamKey::UsingBreatheFire => set_kind(e, seqs::kinds::BREATHE_FIRE, p.v != 0),
        ParamKey::UsingChomp => set_kind(e, seqs::kinds::CHOMP, p.v != 0),
        ParamKey::IsKickedPlayer => {
            e.p[END_PLAYER_ACTION] = e.p[END_PLAYER_ACTION] & !F_KICKED | if p.v != 0 { F_KICKED } else { 0 }
        }
        // The targets of a MULTIPLE_BLOCK dispatch (`multi_block` pair) above bit 0 of the MOVE
        // word; the empty list of the Select sequence's build changes nothing else.
        // (m37, class a) The only non-empty publisher is InitSelecting's MULTI_BLOCK, which
        // publishes the dispatch first and checks the pair (`pair_valid`).
        ParamKey::BlockTargets => {
            let multi = dispatch_of(e) == Some(PlayerAction::MultipleBlock);
            if multi && crate::steps::multi_block::pair_valid(p.v) {
                e.p[MOVE] = (e.p[MOVE] & HAS_MOVE_STACK) | ((p.v as u16) << 1) as i16;
            } else {
                recv_assert!(p.v == 0, "BLOCK_TARGETS {} without a multiple block dispatch", p.v);
            }
        }
        // (m37) `bloodlust_action`, the action + 1 in bits 8 to 14 of the END_TURN word. The
        // publisher (blood_lust.rs) sends NONE or an action.
        ParamKey::BloodLustAction => {
            let w = if p.v >= 0 && (p.v as usize) < PlayerAction::COUNT { p.v as i16 + 1 } else { 0 };
            recv_assert!(p.v == NONE as i32 || w != 0, "BLOOD_LUST_ACTION {}", p.v);
            e.p[END_TURN] = e.p[END_TURN] & !BLOODLUST_MASK | w << BLOODLUST_SHIFT;
        }
        ParamKey::HailMaryPassFlag => return unheld(p.v == 0),
        ParamKey::BallAndChainRrSetting => return unheld(p.v == NONE as i32),
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET, MOVING, STANDING};
    use crate::state::{stat, SkillSet};

    const P1: Slot = 3;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// An acting player on (5,5), shown moving.
    fn acting(action: PlayerAction) -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.board.set_coord(P1, Coord::new(5, 5));
        c.pos.board.set_state(P1, PState(MOVING | BIT_ACTIVE));
        c.pos.players[P1 as usize].stats[stat::MA] = 6;
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(action);
        c
    }

    fn step() -> Entry {
        Entry::new(StepId::EndSelecting)
    }

    fn dispatching(a: PlayerAction) -> Entry {
        step().with(DISPATCH, dispatch_word(Some(a)))
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Entry>) {
        let mut fx = Box::new(Fx::new());
        let before = *e;
        let flow = start(c, e, &mut fx);
        assert_eq!(*e, before, "the step keeps its fields");
        assert_eq!(c.dice.calls, 0);
        (flow, fx.pushed().to_vec())
    }

    fn pushed_by(build: impl Fn(&mut Fx)) -> Vec<Entry> {
        let mut fx = Box::new(Fx::new());
        build(&mut fx);
        fx.pushed().to_vec()
    }

    fn end_seq(end_turn: bool, check_forgo: bool) -> Vec<Entry> {
        pushed_by(|fx| {
            seqs::end_player_action(
                fx,
                &seqs::EndPlayerActionParams { feeding_allowed: true, end_player_action: true, end_turn, check_forgo },
            )
        })
    }

    fn block_seq(defender: Slot) -> Vec<Entry> {
        pushed_by(|fx| seqs::block(fx, &seqs::BlockParams { block_defender: defender }))
    }

    fn move_seq(len: usize, start: Coord) -> Vec<Entry> {
        pushed_by(|fx| {
            seqs::move_(fx, &seqs::MoveParams { move_stack_len: len, gaze_victim: NO_SLOT, move_start: start, bloodlust_action: None })
        })
    }

    #[test]
    fn the_dispatch_names_are_one_per_action() {
        assert_eq!(DISPATCH_NAMES.len(), PlayerAction::COUNT + 1);
        assert_eq!(DISPATCH_NAMES[dispatch_word(Some(PlayerAction::Move)) as usize], "move");
        assert_eq!(DISPATCH_NAMES[dispatch_word(Some(PlayerAction::StandUpBlitz)) as usize], "standUpBlitz");
        assert_eq!(DISPATCH_NAMES[dispatch_word(Some(PlayerAction::SquigRage)) as usize], "squigRage");
        assert_eq!(dispatch_of(&step()), None);
        for a in PlayerAction::ALL {
            assert_eq!(dispatch_of(&dispatching(a)), Some(a));
        }
        let mut names = DISPATCH_NAMES.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), DISPATCH_NAMES.len());
    }

    /// `start_returns_next`: no acting player and nothing to dispatch opens the Move sequence
    /// without parameters (the engine's `unwrap_or(Move)`).
    #[test]
    fn nothing_selected_opens_the_move_sequence() {
        let mut c = ctx();
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, move_seq(0, Coord::NONE));
    }

    /// `end_turn_true_pushes_end_player_action_sequence`, `end_player_action_true_pushes_sequence`,
    /// `check_forgo_propagated_to_end_player_action_sequence`: before any dispatch.
    #[test]
    fn the_end_of_the_turn_or_the_action_pushes_end_player_action() {
        for (end_turn, end_action, forgo) in [(true, false, false), (false, true, false), (true, false, true), (true, true, true)] {
            let mut c = acting(PlayerAction::Block);
            let mut e = dispatching(PlayerAction::Block)
                .with(END_TURN, end_turn as i16)
                .with(END_PLAYER_ACTION, end_action as i16)
                .with(CHECK_FORGO, forgo as i16);
            let position = (c.pos.acting, c.pos.board.state(P1));
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, end_seq(end_turn, forgo));
            assert_eq!(pushed[0].step, StepId::PlaceCarriedPlayer);
            assert_eq!((c.pos.acting, c.pos.board.state(P1)), position);
        }
    }

    /// `ending_the_action_clears_the_multi_block_targets` (m37): the engine clears the players
    /// of the field model's list, which no engine step fills, so a mark set straight on a state
    /// (Furious Outburst's stab target) stays, and the action ends as without it.
    #[test]
    fn a_mark_outside_the_list_stays_at_the_end() {
        for bit in [BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_STAB_TARGET] {
            let mut c = acting(PlayerAction::Move);
            c.pos.board.set_coord(40, Coord::new(6, 5));
            c.pos.board.set_state(40, PState(STANDING | bit));
            let (flow, pushed) = run(&mut c, &mut step().with(END_PLAYER_ACTION, 1));
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, end_seq(false, false));
            assert_eq!(c.pos.board.state(40), Some(PState(STANDING | bit)));
        }
    }

    /// `set_parameter_bloodlust_action` and the Blood Lust arm of `execute_step` (:302-329): the
    /// changed action is dispatched under Blood Lust, without the parameters for a moving one;
    /// MOVE changes the player action first. Not suffering, the stored action is not read.
    #[test]
    fn the_blood_lust_action_is_dispatched_while_suffering() {
        // Declared BLOCK, changed to MOVE by the dialog.
        let mut c = acting(PlayerAction::Block);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
        let mut e = dispatching(PlayerAction::Block);
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, PlayerAction::Move as i32), Recv::Consumed);
        assert_eq!(bloodlust_of(&e), Some(PlayerAction::Move));
        give(&mut e, ParamKey::MoveStack, 1);
        let mut fx = Box::new(Fx::new());
        let flow = start(&mut c, &mut e, &mut fx);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.pushed().to_vec(), move_seq(0, Coord::NONE));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        // NONE clears it.
        assert_eq!(give(&mut e, ParamKey::BloodLustAction, NONE as i32), Recv::Consumed);
        assert_eq!(bloodlust_of(&e), None);
        // Not suffering: the step's own dispatch.
        let mut c = acting(PlayerAction::Block);
        let mut e = dispatching(PlayerAction::Block);
        give(&mut e, ParamKey::BloodLustAction, PlayerAction::Move as i32);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, block_seq(NO_SLOT));
        // A changed STAND_UP_BLITZ is a BLITZ_SELECT: dispatched (with the parameters, which it
        // does not read), the player action kept.
        let mut c = acting(PlayerAction::StandUpBlitz);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let mut e = step();
        give(&mut e, ParamKey::BloodLustAction, PlayerAction::BlitzSelect as i32);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, pushed_by(|fx| seqs::select_blitz_target(fx)));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::StandUpBlitz));
    }

    /// `dispatch_player_action_move_pushes_move_sequence`, with the path InitSelecting
    /// published: its length and its start reach the Move sequence.
    #[test]
    fn a_dispatched_move_pushes_the_move_sequence_with_its_path() {
        let mut c = acting(PlayerAction::Move);
        c.path = Path::from_slice(&[Coord::new(6, 5), Coord::new(7, 5), Coord::new(8, 6)]).unwrap();
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::DispatchPlayerAction, PlayerAction::Move as i32), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::MoveStack, 3), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32), Recv::Consumed);
        let position = (c.pos.acting, c.pos.board.state(P1));
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, move_seq(3, Coord::new(5, 5)));
        assert_eq!(pushed[0].step, StepId::InitMoving);
        assert_eq!((pushed.last().unwrap().step, pushed.last().unwrap().label), (StepId::EndMoving, Label::END_MOVING));
        assert_eq!((c.pos.acting, c.pos.board.state(P1)), position);
    }

    /// What the sequences are built with. (The steps that take these parameters are not
    /// ported yet, so the pushed entries do not show them.)
    #[test]
    fn the_sequence_parameters_follow_the_fields() {
        let path = Path::from_slice(&[Coord::new(6, 5), Coord::new(7, 5), Coord::new(8, 6)]).unwrap();
        let mut e = step();
        give(&mut e, ParamKey::MoveStack, 3);
        give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32);
        let m = move_params(&e, &path, true);
        assert_eq!((m.move_stack_len, m.move_start, m.gaze_victim, m.bloodlust_action), (3, Coord::new(5, 5), NO_SLOT, None));
        let m = move_params(&e, &path, false);
        assert_eq!((m.move_stack_len, m.move_start, m.gaze_victim, m.bloodlust_action), (0, Coord::NONE, NO_SLOT, None));
        // A start without a stack (the trimmed path came out empty).
        let mut e = step();
        give(&mut e, ParamKey::MoveStack, 0);
        give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32);
        let m = move_params(&e, &path, true);
        assert_eq!((m.move_stack_len, m.move_start), (0, Coord::new(5, 5)));
        for (end_turn, forgo) in [(false, false), (true, false), (false, true), (true, true)] {
            let e = step().with(END_PLAYER_ACTION, 1).with(END_TURN, end_turn as i16).with(CHECK_FORGO, forgo as i16);
            let p = end_params(&e);
            assert_eq!((p.feeding_allowed, p.end_player_action, p.end_turn, p.check_forgo), (true, true, end_turn, forgo));
        }
    }

    /// A dispatched move with no path (the engine's empty `move_stack`, no `move_start`).
    #[test]
    fn a_dispatched_move_without_a_path_pushes_the_bare_move_sequence() {
        let mut c = acting(PlayerAction::Move);
        c.path = Path::from_slice(&[Coord::new(9, 9)]).unwrap();
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::Move));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, move_seq(0, Coord::NONE));
    }

    /// Nothing dispatched: the acting player's action, without the parameters the step holds.
    #[test]
    fn the_acting_players_action_is_dispatched_without_parameters() {
        let mut c = acting(PlayerAction::Move);
        c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
        let mut e = step();
        give(&mut e, ParamKey::MoveStack, 1);
        give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, move_seq(0, Coord::NONE));
        // A block: the Block sequence without the defender the step holds.
        let mut c = acting(PlayerAction::Block);
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, 40), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, block_seq(NO_SLOT));
    }

    /// `dispatch_player_action_block_pushes_block_sequence`: the Block sequence, with the
    /// defender BLOCK_DEFENDER_ID gave the step (`set_parameter_block_defender_id`).
    #[test]
    fn a_dispatched_block_pushes_the_block_sequence_with_its_defender() {
        let mut c = acting(PlayerAction::Block);
        let mut e = dispatching(PlayerAction::Block);
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, 40), Recv::Consumed);
        assert_eq!(e.p, dispatching(PlayerAction::Block).p, "the defender has no payload word");
        let position = (c.pos.acting, c.pos.board.state(P1));
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, block_seq(40));
        assert_eq!(pushed[0].step, StepId::InitBlocking);
        assert_eq!((c.pos.acting, c.pos.board.state(P1)), position);
        // Without a defender: the sequence that waits for one.
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::Block));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, block_seq(NO_SLOT));
        // NO_PLAYER is no defender (m37).
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, NO_PLAYER as i32), Recv::Consumed);
        assert_eq!(e.phase, 0);
    }

    /// The engine's Move arm: every action in it opens the Move sequence.
    #[test]
    fn the_moving_actions_open_the_move_sequence() {
        for a in [
            PlayerAction::FoulMove,
            PlayerAction::PassMove,
            PlayerAction::ThrowTeamMateMove,
            PlayerAction::KickTeamMateMove,
            PlayerAction::HandOverMove,
            PlayerAction::Gaze,
            PlayerAction::GazeMove,
            PlayerAction::PuntMove,
            PlayerAction::SecureTheBall,
        ] {
            let mut c = acting(a);
            // Pinned: only MOVE itself is turned away.
            c.pos.board.set_state(P1, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
            let (flow, pushed) = run(&mut c, &mut dispatching(a));
            assert_eq!(flow, Flow::Next, "{a:?}");
            assert_eq!(pushed, move_seq(0, Coord::NONE), "{a:?}");
        }
    }

    /// `dispatch_player_action_punt_pushes_punt_sequence`: PUNT pushes the Punt sequence.
    #[test]
    fn a_dispatched_punt_pushes_the_punt_sequence() {
        let mut c = acting(PlayerAction::Punt);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::Punt));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, pushed_by(seqs::punt));
        assert_eq!(pushed[0].step, StepId::InitPunt);
    }

    /// The engine's WISDOM_OF_THE_WHITE_DWARF and RAIDING_PARTY arms
    /// (`StepEndSelecting` :635-661): the Select sequence with the persistence update, then
    /// the skill's sequence over it.
    #[test]
    fn wisdom_and_raiding_party_push_their_sequences_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::WisdomOfTheWhiteDwarf));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], [Entry::new(StepId::WisdomOfTheWhiteDwarf)]);
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::RaidingParty));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(seqs::raiding_party)[..]);
        assert_eq!(pushed.last().map(|e| e.step), Some(StepId::RaidingParty));
    }

    /// The engine's THROW_KEG arm (`ThrowKeg::build_sequence` with `target_player_id`): the
    /// ThrowKeg sequence with the held target, or none.
    #[test]
    fn the_keg_pushes_its_sequence_with_the_target() {
        for t in [NO_SLOT, 40] {
            let mut c = acting(PlayerAction::ThrowKeg);
            let mut e = dispatching(PlayerAction::ThrowKeg);
            if t != NO_SLOT {
                assert_eq!(give(&mut e, ParamKey::TargetPlayerId, t as i32), Recv::Consumed);
            }
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, pushed_by(|fx| seqs::throw_keg(fx, t)));
        }
    }

    /// The engine's AUTO_GAZE_ZOAT arm (`StepEndSelecting` :746-759): the Select sequence, then
    /// the AutoGazeZoat sequence with the acting player's state as OLD_PLAYER_STATE.
    #[test]
    fn the_zoat_gaze_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let state = c.pos.board.state(P1).unwrap();
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::AutoGazeZoat));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(|fx| seqs::auto_gaze_zoat(fx, Some(state.0 as i32)))[..]);
        let last = pushed.last().unwrap();
        assert_eq!((last.step, last.label), (StepId::AutoGazeZoat, crate::enums::Label::END));
        assert_eq!(last.phase, crate::steps::auto_gaze_zoat::PH_OLD);
        assert_eq!(last.p[crate::steps::auto_gaze_zoat::FAILURE], crate::enums::Label::END_SELECTING as i16);
    }

    /// The engine's BLACK_INK arm (`StepEndSelecting` :699-712), the twin of the Zoat's; the
    /// BlackInk sequence (generator black_ink.rs `black_ink_last_step_labelled_end`).
    #[test]
    fn the_black_ink_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let state = c.pos.board.state(P1).unwrap();
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::BlackInk));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(|fx| seqs::black_ink(fx, Some(state.0 as i32)))[..]);
        let last = pushed.last().unwrap();
        assert_eq!((last.step, last.label), (StepId::BlackInk, crate::enums::Label::END));
        assert_eq!(last.phase, crate::steps::auto_gaze_zoat::PH_OLD);
        assert_eq!(last.p[crate::steps::auto_gaze_zoat::FAILURE], crate::enums::Label::END_SELECTING as i16);
    }

    /// The engine's BALEFUL_HEX arm (`StepEndSelecting` :686-697): the Select sequence, then the
    /// BalefulHex sequence with the failure label END_SELECTING.
    #[test]
    fn the_hex_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::BalefulHex));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(seqs::baleful_hex)[..]);
        assert_eq!(pushed.last().map(|e| e.step), Some(StepId::BalefulHex));
    }

    /// The engine's CATCH_OF_THE_DAY arm (`StepEndSelecting` :715-726): the Select sequence,
    /// then the CatchOfTheDay sequence (activation, CATCH_OF_THE_DAY labelled END with the
    /// failure label END_SELECTING).
    #[test]
    fn the_catch_of_the_day_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::CatchOfTheDay));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(seqs::catch_of_the_day)[..]);
        let last = pushed.last().unwrap();
        assert_eq!((last.step, last.label), (StepId::CatchOfTheDay, crate::enums::Label::END));
        assert_eq!(last.p[crate::steps::catch_of_the_day::FAILURE], crate::enums::Label::END_SELECTING as i16);
    }

    /// The engine's LOOK_INTO_MY_EYES arm (`StepEndSelecting` :674-683): the LookIntoMyEyes
    /// sequence alone (PUSH_SELECT, no end label), no Select sequence under it.
    #[test]
    fn look_into_my_eyes_pushes_its_sequence_alone() {
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::LookIntoMyEyes));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..], pushed_by(seqs::look_into_my_eyes)[..]);
        assert_eq!(pushed.last().map(|e| e.step), Some(StepId::LookIntoMyEyes));
    }

    /// The engine's THEN_I_STARTED_BLASTIN arm (`StepEndSelecting` :728-737): the Select
    /// sequence, then the ThenIStartedBlastin sequence.
    #[test]
    fn the_blast_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::Move);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::ThenIStartedBlastin));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(seqs::then_i_started_blastin)[..]);
    }

    /// `dispatch_treacherous_pushes_select_first_special_last`,
    /// `dispatch_player_action_treacherous_pushes_two_sequences` (the TREACHEROUS arm): the
    /// Select sequence, then the Treacherous sequence over it, so the TREACHEROUS step comes
    /// before the select re-prompt.
    #[test]
    fn the_treacherous_stab_pushes_its_sequence_over_the_select_sequence() {
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }));
        let mut c = acting(PlayerAction::PassMove);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::Treacherous));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed[..select.len()], select[..]);
        assert_eq!(pushed[select.len()..], pushed_by(seqs::treacherous)[..]);
        assert!(pushed[select.len()..].iter().any(|e| e.step == StepId::Treacherous));
    }

    /// `dispatch_player_action_block_pushes_block_sequence` and its siblings (treacherous,
    /// throw keg, furious outburst): the generators are not there. Every action outside the ported arms is unported and changes
    /// nothing.
    #[test]
    fn every_other_dispatch_is_unported() {
        let ported = [
            PlayerAction::Move,
            PlayerAction::FoulMove,
            PlayerAction::PassMove,
            PlayerAction::ThrowTeamMateMove,
            PlayerAction::KickTeamMateMove,
            PlayerAction::HandOverMove,
            PlayerAction::Gaze,
            PlayerAction::GazeMove,
            PlayerAction::PuntMove,
            PlayerAction::SecureTheBall,
            PlayerAction::RemoveConfusion,
            PlayerAction::StandUp,
            PlayerAction::StandUpBlitz,
            PlayerAction::Forgo,
            PlayerAction::Block,
            PlayerAction::Blitz,
            PlayerAction::BlitzMove,
            PlayerAction::BlitzSelect,
            PlayerAction::KickEmBlitz,
            PlayerAction::ThrowTeamMate,
            PlayerAction::KickTeamMate,
            PlayerAction::Foul,
            PlayerAction::Pass,
            PlayerAction::HandOver,
            PlayerAction::ThrowBomb,
            PlayerAction::HailMaryPass,
            PlayerAction::Punt,
            PlayerAction::WisdomOfTheWhiteDwarf,
            PlayerAction::RaidingParty,
            PlayerAction::AutoGazeZoat,
            PlayerAction::BlackInk,
            PlayerAction::ThrowKeg,
            PlayerAction::BalefulHex,
            PlayerAction::CatchOfTheDay,
            PlayerAction::LookIntoMyEyes,
            PlayerAction::ThenIStartedBlastin,
            PlayerAction::Treacherous,
            PlayerAction::MultipleBlock,
            PlayerAction::FuriousOutburst,
        ];
        // (m37) The two the engine handles and the fast core does not: SQUIG_RAGE refused at
        // entry (class c), HAIL_MARY_BOMB declared only by the GUI (class a, round 7), both
        // asserted; the rest the engine panics on
        // (`a_dispatch_the_engine_panics_on_is_a_debug_assertion`).
        assert!(!ported.contains(&PlayerAction::HailMaryBomb));
        let mut c = acting(PlayerAction::SquigRage);
        crate::entry::assert_refused_at_entry(Flow::Unported, || run(&mut c, &mut dispatching(PlayerAction::SquigRage)).0);
        let mut c = acting(PlayerAction::HailMaryBomb);
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut dispatching(PlayerAction::HailMaryBomb)).0);
        assert_eq!(PlayerAction::ALL.iter().filter(|a| !ported.contains(a)).count(), PlayerAction::COUNT - ported.len());
    }

    /// `other => panic!("StepEndSelecting: unhandled player action")` (m37, class a).
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "which the engine does not handle")]
    fn a_dispatch_the_engine_panics_on_is_a_debug_assertion() {
        let mut c = acting(PlayerAction::DumpOff);
        run(&mut c, &mut dispatching(PlayerAction::DumpOff));
    }

    /// step_end_selecting.rs MULTIPLE_BLOCK (:491-499): the MultiBlock sequence with the targets
    /// the step holds (22 steps); the targets share the MOVE word, so a move start is not held.
    #[test]
    fn a_multiple_block_dispatch_pushes_the_multi_block_sequence() {
        use crate::steps::multi_block::pair_of;
        let mut c = acting(PlayerAction::MultipleBlock);
        let mut e = dispatching(PlayerAction::MultipleBlock);
        let pair = pair_of(40, 41);
        assert_eq!(give(&mut e, ParamKey::BlockTargets, pair as i32), Recv::Consumed);
        assert_eq!(multi_block_targets(&e), pair);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed.len(), 22);
        let fork = pushed.iter().find(|x| x.step == StepId::MultipleBlockFork).unwrap();
        assert_eq!(fork.p[crate::steps::multi_block::multiple_block_fork::TARGETS], pair);
    }

    /// (m37, class a) A move start with a multiple block is never published (a debug assertion
    /// outside the unit tests, whose interest probe sends every value): it is taken.
    #[test]
    fn a_move_start_with_a_multiple_block_is_taken() {
        let mut e = dispatching(PlayerAction::MultipleBlock);
        give(&mut e, ParamKey::BlockTargets, crate::steps::multi_block::pair_of(40, 41) as i32);
        assert_eq!(give(&mut e, ParamKey::MoveStart, Coord::new(3, 3).pack() as i32), Recv::Consumed);
    }

    /// `dispatch_player_action_pass_pushes_pass_sequence`: PASS, HAND_OVER, THROW_BOMB and
    /// HAIL_MARY_PASS open the Pass sequence, with the target square the step holds when it
    /// dispatches its own action.
    #[test]
    fn a_pass_or_hand_over_opens_the_pass_sequence() {
        for a in [PlayerAction::Pass, PlayerAction::HandOver, PlayerAction::ThrowBomb, PlayerAction::HailMaryPass] {
            let target = Coord::new(5, 5);
            let mut c = acting(a);
            let mut e = dispatching(a).with(TARGET, target.pack() + 1);
            let (flow, pushed) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, pushed_by(|fx| seqs::pass(fx, &seqs::PassParams { target_coordinate: target })));
            // Without a dispatch of its own: no target.
            let mut c = acting(a);
            let (flow, pushed) = run(&mut c, &mut step().with(TARGET, target.pack() + 1));
            assert_eq!(flow, Flow::Next);
            assert_eq!(pushed, pushed_by(|fx| seqs::pass(fx, &seqs::PassParams { target_coordinate: Coord::NONE })));
        }
    }

    /// The engine's `Move if pinned` arm and the gaze arm before it.
    #[test]
    fn a_pinned_move_ends_the_action_or_selects_again() {
        let mut c = acting(PlayerAction::Move);
        c.pos.board.set_state(P1, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::Move));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));

        let gazer = |used: bool, active: bool| {
            let mut c = acting(PlayerAction::Move);
            c.pos.board.set_state(P1, PState(MOVING | BIT_ROOTED | if active { BIT_ACTIVE } else { 0 }));
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::HypnoticGaze);
            c.pos.players[P1 as usize].set_skills(skills);
            if used {
                c.pos.used[P1 as usize].insert(SkillId::HypnoticGaze);
            }
            c
        };
        let select = pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: false, is_blitz_move: false }));
        let (flow, pushed) = run(&mut gazer(false, true), &mut dispatching(PlayerAction::Move));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, select);
        assert_eq!(pushed[0].step, StepId::InitSelecting);
        // A used gaze or an inactive player cannot gaze: the action ends.
        for mut c in [gazer(true, true), gazer(false, false)] {
            assert_eq!(run(&mut c, &mut dispatching(PlayerAction::Move)).1, end_seq(false, false));
        }
        // Not pinned: the gazer moves.
        let mut c = gazer(false, true);
        c.pos.board.set_state(P1, PState(MOVING | BIT_ACTIVE));
        assert_eq!(run(&mut c, &mut dispatching(PlayerAction::Move)).1, move_seq(0, Coord::NONE));
    }

    /// `dispatch_player_action_stand_up_pushes_end_player_action`,
    /// `dispatch_player_action_remove_confusion_sets_has_moved`, and FORGO.
    #[test]
    fn the_actions_that_only_end_push_end_player_action() {
        for (a, flag) in [(PlayerAction::StandUp, 0), (PlayerAction::RemoveConfusion, ap::HAS_MOVED), (PlayerAction::Forgo, ap::FORGONE)] {
            let mut c = acting(a);
            let mut fx = Box::new(Fx::new());
            let flags = c.pos.acting.flags;
            assert_eq!(start(&mut c, &mut dispatching(a), &mut fx), Flow::Next, "{a:?}");
            assert_eq!(fx.pushed(), &end_seq(false, false)[..]);
            assert_eq!(c.pos.acting.flags, flags | flag, "{a:?}");
        }
    }

    /// `dispatch_player_action_stand_up_blitz_sets_blitz_used`: the blitz is used and the
    /// acting player is the blitzing player; a used blitz changes nothing.
    #[test]
    fn a_stand_up_blitz_uses_up_the_blitz() {
        use crate::state::td;
        let mut c = acting(PlayerAction::StandUpBlitz);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::StandUpBlitz));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, end_seq(false, false));
        let t = *c.pos.active_turn();
        assert!(t.flag(td::BLITZ_USED));
        assert_eq!(t.blitzing, P1);
        let turn = c.pos.turn;
        c.pos.acting.slot = P1 + 1;
        run(&mut c, &mut dispatching(PlayerAction::StandUpBlitz));
        assert_eq!(c.pos.turn, turn);
    }

    /// `dispatch_player_action_blitz_select_pushes_select_blitz_target`,
    /// `dispatch_player_action_blitz_move_pushes_blitz_move_sequence`,
    /// `dispatch_player_action_blitz_pushes_the_blitz_block_sequence_only`.
    #[test]
    fn the_blitz_dispatches_push_their_sequences() {
        let mut c = acting(PlayerAction::BlitzMove);
        let (flow, pushed) = run(&mut c, &mut dispatching(PlayerAction::BlitzSelect));
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, pushed_by(seqs::select_blitz_target));
        assert_eq!(pushed[0].step, StepId::SelectBlitzTarget);

        c.path = Path::from_slice(&[Coord::new(6, 5), Coord::new(7, 5)]).unwrap();
        let mut e = dispatching(PlayerAction::BlitzMove);
        give(&mut e, ParamKey::MoveStack, 2);
        give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        let want = |len, start| {
            pushed_by(|fx| seqs::blitz_move(fx, &seqs::BlitzMoveParams { move_stack_len: len, gaze_victim: NO_SLOT, move_start: start }))
        };
        assert_eq!(pushed, want(2, Coord::new(5, 5)));
        assert_eq!((pushed.len(), pushed[0].step), (29, StepId::InitMoving));
        // The acting player's own BLITZ_MOVE, without the parameters.
        let mut held = step();
        give(&mut held, ParamKey::MoveStack, 2);
        assert_eq!(run(&mut c, &mut held).1, want(0, Coord::NONE));

        let mut e = dispatching(PlayerAction::Blitz);
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, 41), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, 40), Recv::Consumed);
        for key in [ParamKey::UsingStab, ParamKey::UsingChainsaw, ParamKey::UsingVomit, ParamKey::UsingBreatheFire, ParamKey::UsingChomp] {
            assert_eq!(give(&mut e, key, 0), Recv::Consumed);
        }
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, pushed_by(|fx| seqs::blitz_block(fx, &seqs::BlitzBlockParams { block_defender: 40, publish_defender: false })));
        assert_eq!((pushed.len(), pushed[0].step), (53, StepId::InitBlocking));
        assert!(!pushed.iter().any(|p| p.step == StepId::InitActivation));
    }

    /// The Blood Lust arm with no Blood Lust action held: the dispatched action with its
    /// parameters; without one, an acting player whose action does not move is changed to MOVE
    /// and the Move sequence opens without parameters.
    #[test]
    fn a_player_suffering_blood_lust_moves() {
        let mut c = acting(PlayerAction::Move);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        c.path = Path::from_slice(&[Coord::new(6, 5)]).unwrap();
        let mut e = dispatching(PlayerAction::Move);
        give(&mut e, ParamKey::MoveStack, 1);
        give(&mut e, ParamKey::MoveStart, Coord::new(5, 5).pack() as i32);
        assert_eq!(run(&mut c, &mut e).1, move_seq(1, Coord::new(5, 5)));
        // The acting player's own moving action, kept.
        let mut c = acting(PlayerAction::Move);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let position = (c.pos.acting, c.pos.board.state(P1));
        assert_eq!(run(&mut c, &mut step()).1, move_seq(0, Coord::NONE));
        assert_eq!((c.pos.acting, c.pos.board.state(P1)), position);
        // A block becomes a move.
        let mut c = acting(PlayerAction::Block);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        let (flow, pushed) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, move_seq(0, Coord::NONE));
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Move));
        assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        assert!(!c.pos.move_squares.as_slice().is_empty());
        // A dispatched blitz or block: the dispatch as without Blood Lust; a blitz changes the
        // player action to BLITZ first.
        for a in [PlayerAction::Blitz, PlayerAction::Block] {
            let mut plain = acting(PlayerAction::Move);
            let want = run(&mut plain, &mut dispatching(a));
            assert_eq!(want.0, Flow::Next);
            let mut c = acting(PlayerAction::Move);
            c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
            assert_eq!(run(&mut c, &mut dispatching(a)), want);
            let changed = if a == PlayerAction::Blitz { Some(PlayerAction::Blitz) } else { Some(PlayerAction::Move) };
            assert_eq!(c.pos.acting.action, changed);
        }
    }

    /// `set_parameter_move_stack`, `set_parameter_check_forgo`,
    /// `set_parameter_dispatch_player_action`: the held fields are stored and consumed.
    #[test]
    fn the_held_parameters_are_stored_and_consumed() {
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::NrOfDice, 2), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::DispatchPlayerAction, PlayerAction::Block as i32), Recv::Consumed);
        assert_eq!(e.p, [1, 1, dispatch_word(Some(PlayerAction::Block)) | 2 << DICE_SHIFT, 0, 0, 1]);
        assert_eq!(dispatch_of(&e), Some(PlayerAction::Block));
        assert_eq!(give(&mut e, ParamKey::DispatchPlayerAction, NONE as i32), Recv::Consumed);
        assert_eq!(dispatch_of(&e), None);
        // The dice keep their bits; a negative count is two's complement; too many are unknown.
        assert_eq!(e.p[DISPATCH], 2 << DICE_SHIFT);
        assert_eq!(give(&mut e, ParamKey::NrOfDice, -3), Recv::Consumed);
        assert_eq!(e.p[DISPATCH], 0xd << DICE_SHIFT);
        // The target square of a pass.
        assert_eq!(give(&mut e, ParamKey::TargetCoordinate, Coord::new(5, 5).pack() as i32), Recv::Consumed);
        assert_eq!(e.p[TARGET], Coord::new(5, 5).pack() + 1);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 0), Recv::Consumed);
        assert_eq!(e.p[END_TURN], 0);
    }

    /// The move word: the stack bit and the start live side by side, in either order.
    #[test]
    fn the_move_stack_and_its_start_share_a_word() {
        for start in [Coord::new(0, 0), Coord::new(5, 5), Coord::new(25, 14)] {
            let mut e = step();
            assert_eq!(move_start_of(&e), Coord::NONE);
            assert_eq!(give(&mut e, ParamKey::MoveStart, start.pack() as i32), Recv::Consumed);
            assert_eq!((move_start_of(&e), e.p[MOVE] & HAS_MOVE_STACK), (start, 0));
            // An empty stack over an empty stack discards nothing.
            assert_eq!(give(&mut e, ParamKey::MoveStack, 0), Recv::Consumed);
            assert_eq!(give(&mut e, ParamKey::MoveStack, 4), Recv::Consumed);
            assert_eq!((move_start_of(&e), e.p[MOVE] & HAS_MOVE_STACK), (start, 1));
            assert_eq!(give(&mut e, ParamKey::MoveStart, Coord::new(1, 2).pack() as i32), Recv::Consumed);
            assert_eq!((move_start_of(&e), e.p[MOVE] & HAS_MOVE_STACK), (Coord::new(1, 2), 1));
        }
        // A loaded entry: `moveStack` non-empty is 1, no start.
        let e = step().with(MOVE, 1);
        assert_eq!(move_start_of(&e), Coord::NONE);
    }

    /// `a_failed_blood_lust_discarding_a_delivered_stack_settles_the_debt`: the discard
    /// (`in_game`) clears the debt the game records; `a_failed_blood_lust_with_no_delivered_
    /// stack_keeps_the_debt`: nothing delivered, nothing to settle.
    #[test]
    fn an_emptied_move_stack_settles_the_blood_lust_debt() {
        for delivered in [true, false] {
            let mut c = acting(PlayerAction::Move);
            c.pos.acting.set_flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK, true);
            let mut e = step();
            if delivered {
                give(&mut e, ParamKey::MoveStack, 1);
            }
            let p = Param { key: ParamKey::MoveStack, v: 0 };
            in_game(&mut c.pos, &e, &p);
            assert_eq!(give(&mut e, ParamKey::MoveStack, 0), Recv::Consumed);
            assert_eq!(e.p[MOVE] & HAS_MOVE_STACK, 0);
            assert_eq!(c.pos.acting.flag(ap::BLOOD_LUST_DISCARDS_MOVE_STACK), !delivered);
        }
    }

    /// `set_parameter_block_defender_id`, `set_parameter_using_stab`,
    /// `set_parameter_block_targets`: fields without a word take only the value they have.
    #[test]
    fn the_unheld_parameters_are_consumed_only_when_they_change_nothing() {
        let none_player = NO_PLAYER as i32;
        let unchanged = [
            (ParamKey::GazeVictimId, none_player),
            (ParamKey::ThrownPlayerId, none_player),
            (ParamKey::KickedPlayerId, none_player),
            (ParamKey::TargetPlayerId, none_player),
            (ParamKey::UsingStab, 0),
            (ParamKey::UsingChainsaw, 0),
            (ParamKey::UsingVomit, 0),
            (ParamKey::UsingBreatheFire, 0),
            (ParamKey::UsingChomp, 0),
            (ParamKey::HailMaryPassFlag, 0),
            (ParamKey::IsKickedPlayer, 0),
            (ParamKey::BlockTargets, 0),
            (ParamKey::BloodLustAction, NONE as i32),
            (ParamKey::BallAndChainRrSetting, NONE as i32),
        ];
        for (key, v) in unchanged {
            let mut e = step();
            assert_eq!(give(&mut e, key, v), Recv::Consumed, "{key:?}");
            assert_eq!(e, step());
        }
        // (m37) The empty defender ids are no defender; the values no fast publisher sends
        // (a kicked player id, a hail mary flag, targets without a multiple block, a ball and
        // chain setting) are debug assertions (`an_unheld_value_is_a_debug_assertion`).
        for key in [ParamKey::BlockDefenderId, ParamKey::FoulDefenderId] {
            let mut e = step();
            assert_eq!(give(&mut e, key, none_player), Recv::Consumed, "{key:?}");
            assert_eq!(e, step());
        }
        // The block kinds are held, each its own bit, and false clears it again.
        let kinds = [
            (ParamKey::UsingStab, seqs::kinds::STAB),
            (ParamKey::UsingChainsaw, seqs::kinds::CHAINSAW),
            (ParamKey::UsingVomit, seqs::kinds::VOMIT),
            (ParamKey::UsingBreatheFire, seqs::kinds::BREATHE_FIRE),
            (ParamKey::UsingChomp, seqs::kinds::CHOMP),
        ];
        for (key, k) in kinds {
            let mut e = step();
            assert_eq!(give(&mut e, key, 1), Recv::Consumed, "{key:?}");
            assert_eq!(kinds_of(&e), k);
            assert_eq!(dispatch_of(&e), dispatch_of(&step()));
            assert_eq!(give(&mut e, key, 0), Recv::Consumed, "{key:?}");
            assert_eq!(e, step());
        }
        // The keg's target is held above the end of the turn, which leaves it alone, and the
        // empty id clears it.
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 40), Recv::Consumed);
        assert_eq!(keg_target_of(&e), 40);
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Consumed);
        assert_eq!((keg_target_of(&e), e.p[END_TURN] & F_END_TURN), (40, 1));
        assert_eq!(give(&mut e, ParamKey::EndTurn, 0), Recv::Consumed);
        assert_eq!(keg_target_of(&e), 40);
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 63), Recv::Consumed);
        assert_eq!(keg_target_of(&e), 63);
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, none_player), Recv::Consumed);
        assert_eq!(e, step());
        // The gaze victim is held above the end of the action, and the empty id clears it.
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::GazeVictimId, 40), Recv::Consumed);
        assert_eq!(gaze_victim_of(&e), 40);
        assert_eq!(give(&mut e, ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::EndPlayerAction, 0), Recv::Consumed);
        assert_eq!(gaze_victim_of(&e), 40);
        assert_eq!(give(&mut e, ParamKey::GazeVictimId, none_player), Recv::Consumed);
        assert_eq!(e, step());
    }

    /// (m37, class a) A value no fast publisher sends for a field without a word, and a player
    /// id out of range (debug assertions outside the unit tests): taken, the step unchanged or
    /// the player none.
    #[test]
    fn an_unheld_value_or_a_player_out_of_range_is_taken_as_none() {
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::KickedPlayerId, 4), Recv::Consumed);
        assert_eq!(e, step());
        assert_eq!(give(&mut e, ParamKey::TargetPlayerId, 64), Recv::Consumed);
        assert_eq!(e, step());
    }

    /// The engine's `dispatch_player_action` BLOCK arm (`Block::with_param(.., using_stab, ..)`):
    /// a dispatched BLOCK with the defender and USING_STAB pushes the Block sequence with the
    /// stab; without the parameters (the acting player's own action) it is a plain block.
    #[test]
    fn a_dispatched_block_carries_the_block_kinds() {
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::BlockDefenderId, 40), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::UsingStab, 1), Recv::Consumed);
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(dispatch_player_action(&mut c, &e, &mut fx, PlayerAction::Block, true), Flow::Next);
        let want = pushed_by(|fx| seqs::block_with_kinds(fx, &seqs::BlockParams { block_defender: 40 }, seqs::kinds::STAB));
        assert_eq!(fx.pushed().to_vec(), want);
        let plain = pushed_by(|fx| seqs::block(fx, &seqs::BlockParams { block_defender: NO_SLOT }));
        assert_ne!(want, plain);
        let mut fx = Box::new(Fx::new());
        assert_eq!(dispatch_player_action(&mut c, &e, &mut fx, PlayerAction::Block, false), Flow::Next);
        assert_eq!(fx.pushed().to_vec(), plain);
    }

    /// `dispatch_player_action_throw_team_mate_pushes_sequence`: the ThrowTeamMate sequence,
    /// with the thrown player THROWN_PLAYER_ID gave the step; the acting player's own action
    /// builds it without one.
    #[test]
    fn a_dispatched_throw_team_mate_pushes_its_sequence_with_the_thrown_player() {
        let want = |thrown| pushed_by(|fx| seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player: thrown, is_kicked: false }));
        let mut c = acting(PlayerAction::ThrowTeamMate);
        let mut e = dispatching(PlayerAction::ThrowTeamMate);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerId, 4), Recv::Consumed);
        assert_eq!(e.p[CHECK_FORGO], 1 | 5 << 1);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 0), Recv::Consumed);
        assert_eq!(thrown_of(&e), 4);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, want(4));
        assert_eq!((pushed.len(), pushed[0].step), (27, StepId::InitThrowTeamMate));
        assert_eq!(pushed[0].p[crate::steps::init_throw_team_mate::THROWN], 5);
        assert!(pushed.iter().any(|p| p.step == StepId::SetDefender));
        let last = pushed.last().unwrap();
        assert_eq!((last.step, pushed[pushed.len() - 2].step, pushed[pushed.len() - 2].label), (StepId::EndThrowTeamMate, StepId::ResetToMove, Label::END_THROW_TEAM_MATE));
        // Without the parameters: no thrown player, no SET_DEFENDER.
        let mut held = step();
        give(&mut held, ParamKey::ThrownPlayerId, 4);
        let (_, pushed) = run(&mut c, &mut held);
        assert_eq!(pushed, want(NO_SLOT));
        assert_eq!(pushed.len(), 26);
        assert_eq!(give(&mut held, ParamKey::ThrownPlayerId, NO_PLAYER as i32), Recv::Consumed);
        assert_eq!(held, step());
    }

    /// `ktm_dispatch_with_params_pushes_kicked_sequence` (the step's
    /// `is_kicked = self.kicked || pa == KickTeamMate`): a dispatched KICK_TEAM_MATE builds the
    /// kicked ThrowTeamMate sequence, and so does a THROW_TEAM_MATE after IS_KICKED_PLAYER; false
    /// clears the flag.
    #[test]
    fn a_dispatched_kick_team_mate_pushes_the_kicked_sequence() {
        let want = |kicked| pushed_by(|fx| seqs::throw_team_mate(fx, &seqs::ThrowTeamMateParams { thrown_player: 4, is_kicked: kicked }));
        assert_ne!(want(true), want(false));
        let mut c = acting(PlayerAction::KickTeamMate);
        let mut e = dispatching(PlayerAction::KickTeamMate);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerId, 4), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 0), Recv::Consumed);
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!((flow, pushed), (Flow::Next, want(true)));

        let mut c = acting(PlayerAction::ThrowTeamMate);
        let mut e = dispatching(PlayerAction::ThrowTeamMate);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::ThrownPlayerId, 4), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 0), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::IsKickedPlayer, 1), Recv::Consumed);
        assert_eq!(e.p[END_PLAYER_ACTION], F_KICKED);
        let mut cleared = e;
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!((flow, pushed), (Flow::Next, want(true)));
        assert_eq!(give(&mut cleared, ParamKey::IsKickedPlayer, 0), Recv::Consumed);
        assert_eq!(cleared.p[END_PLAYER_ACTION], 0);
        let (_, pushed) = run(&mut acting(PlayerAction::ThrowTeamMate), &mut cleared);
        assert_eq!(pushed, want(false));
    }

    /// `dispatch_player_action_foul_pushes_sequence`: the Foul sequence, with the fouled player
    /// FOUL_DEFENDER_ID gave the step; the acting player's own action builds it without one.
    #[test]
    fn a_dispatched_foul_pushes_its_sequence_with_the_fouled_player() {
        let want = |defender| pushed_by(|fx| seqs::foul(fx, &seqs::FoulParams { defender, using_chainsaw: false }));
        let mut c = acting(PlayerAction::Foul);
        let mut e = dispatching(PlayerAction::Foul);
        assert_eq!(give(&mut e, ParamKey::CheckForgo, 1), Recv::Consumed);
        assert_eq!(give(&mut e, ParamKey::FoulDefenderId, 40), Recv::Consumed);
        assert_eq!(e.p[CHECK_FORGO], 1 | 41 << 8);
        assert_eq!((fouled_of(&e), thrown_of(&e)), (40, NO_SLOT));
        let (flow, pushed) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(pushed, want(40));
        assert_eq!(pushed[0].step, StepId::InitFouling);
        assert_eq!(pushed[0].p[crate::steps::init_fouling::DEFENDER], 41);
        assert_eq!(pushed[0].p[crate::steps::init_fouling::GOTO_ON_END], Label::END_FOULING as i16);
        assert!(pushed.iter().any(|p| p.step == StepId::SetDefender));
        let steps = [StepId::FoulChainsaw, StepId::HandleDropPlayerContext, StepId::Foul, StepId::HandleDropPlayerContext, StepId::Apothecary, StepId::Referee, StepId::Bribes, StepId::EjectPlayer];
        let at = pushed.iter().position(|p| p.step == StepId::FoulChainsaw).unwrap();
        for (i, s) in steps.iter().enumerate() {
            assert_eq!(pushed[at + i].step, *s);
        }
        let n = pushed.len();
        assert_eq!((pushed[n - 1].step, pushed[n - 2].step, pushed[n - 2].label), (StepId::EndFouling, StepId::CatchScatterThrowIn, Label::END_FOULING));
        assert_eq!((pushed[n - 3].step, pushed[n - 3].label), (StepId::Apothecary, Label::APOTHECARY_ATTACKER));
        // Without the parameters: no fouled player, no SET_DEFENDER.
        let mut held = step();
        give(&mut held, ParamKey::FoulDefenderId, 40);
        let (_, pushed) = run(&mut c, &mut held);
        assert_eq!(pushed, want(NO_SLOT));
    }

    /// Keys the engine step does not accept pass through unchanged.
    #[test]
    fn other_parameters_pass() {
        for key in [ParamKey::GotoLabelOnEnd, ParamKey::UpdatePersistence, ParamKey::InSelect, ParamKey::CoordinateFrom] {
            let mut e = step();
            assert_eq!(give(&mut e, key, 1), Recv::Pass);
            assert_eq!(e, step());
        }
    }

    /// The Select sequence as built gives the step BLOCK_TARGETS with none: it holds nothing.
    #[test]
    fn a_built_step_holds_nothing() {
        let mut e = step();
        assert_eq!(give(&mut e, ParamKey::BlockTargets, 0), Recv::Consumed);
        assert_eq!(e, step());
        assert_eq!((dispatch_of(&e), move_start_of(&e)), (None, Coord::NONE));
    }
}
