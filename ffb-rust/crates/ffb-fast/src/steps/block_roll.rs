//! bb2025 `StepBlockRoll`: `ffb-engine/src/step/bb2025/block/step_block_roll.rs`, with the dice
//! count of `ServerUtilBlock::total_block_dice` and `ServerUtilPlayer::find_block_strength_of`.
//!
//! Ported: the first roll (the number of dice from both strengths, Horns and its counter on a
//! blitz, the assists of both sides with Guard and its cancelling, the additional assists of
//! Cheering Fans; the dice drawn in order), the wait for the coach, a declined re-roll (it
//! changes nothing: the engine asks its team re-roll half, its skill half and the die choice
//! one after the other on the same dice), the die choice, and the result: the additional
//! assists of the playing team are used up, and NR_OF_DICE, BLOCK_ROLL, DICE_INDEX and
//! BLOCK_RESULT are published.
//!
//! The team re-roll (a bare accept): the re-rolled action becomes "Block" and the source "Team
//! ReRoll"; the step runs again: the re-roll is used (`reroll::use_team`: the bank, then the
//! Loner roll); when it worked the same number of dice is rolled afresh, in order; when it did
//! not, the dice stay. Either way the step waits for the die choice with the source kept.
//!
//! The Brawler re-roll (`UseBrawler`): the source "Brawler"; the step runs again: `use_reroll`
//! (the skill branch, `reroll::use_skill`); when it worked, Brawler (`canRerollSingleBothDown`)
//! is marked used unless the option `allowBrawlerOnBothBlocks` (`opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS`)
//! is on, one block die is drawn and put in place of the first Both Down
//! (`handle_implicit_reroll_index`; the index becomes the die index); when it did not, the dice
//! stay. The Pro re-roll (`UseProReRollForBlock`): the source "Pro" and the die index; the step
//! runs again: `use_reroll` (`reroll::use_pro`: the used-Pro bit and the Pro roll); when it
//! worked, Pro (`canRerollOncePerTurn`) is marked used and one block die replaces the die at
//! the index. Either way the step waits for the die choice with the source kept. The Hatred
//! re-roll (`UseHatred`, `act::USE_HATRED`): the source "Hatred"; `use_reroll` (the skill
//! branch); when it worked one block die is drawn and put in place of the first Skull
//! (`handle_implicit_reroll_index(Skull)`), nothing marked. (Whether it is offered,
//! `evaluateHatredAvailability`, is `PlayerData::hatred_of` against the game's defender.)
//!
//! A block on a player of the attacker's own team (Ball & Chain, Animal Savagery, a Blood Lust
//! bite): no assists on either side when either has `ignoreBlockAssists`, else the assists of
//! `find_block_strength_core` with the defender's team (the attacker's) marking both sides.
//!
//! The single-die skill re-rolls (`UseSingleBlockDieReRoll`, `act::USE_SINGLE_BLOCK_DIE`: Lord
//! of Chaos, Unstoppable Momentum, Woodland Fury, Working in Tandem by their source names): the
//! source and the die index; the step runs again: `use_reroll` (the skill branch,
//! `reroll::use_skill`); when it worked one block die replaces the die at the index and the
//! skill is marked used. The multi-dice re-roll (`UseMultiBlockDiceReRoll`,
//! `act::USE_MULTI_BLOCK_DICE`, Savage Blow): the source is the acting player's
//! `canReRollAnyNumberOfBlockDice` skill; when the re-roll worked the skill is marked used and
//! one die is drawn for each index, in order, and put there (no index: all the dice afresh).
//! The indexes are not in the engine's JSON: a later pass with the Savage Blow source is decided
//! only when the re-roll cannot work.
//!
//! Unported: Consummate Professional
//! (its command has no action kind, and a step loaded with its source is not entered); a named Pro composition (`UseNamedProReRollForBlock`, no action kind); a
//! multi-dice re-roll by a player without exactly one
//! `canReRollAnyNumberOfBlockDice` skill (Savage Blow).
//!
//! The target selection's `canAddBlockDie` skill (Gored by the Bull and the like, recorded in
//! its used skills): one more die on a block of one or two dice, and the skill marked used
//! then. Unported: more than one used skill with the property.
//!
//! Payload: the number of dice (negative: the defender's coach chooses), the dice
//! ([`pack_dice`]), the chosen index, the result (discriminant + 1, 0 = none), the index of a
//! re-rolled die + 1 (never set natively), and one word for `successful_dauntless` and the
//! re-roll state. `double_target_strength` is not in the engine's JSON: bit 0 of
//! `Entry::phase`.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, action};
use crate::report::Rep;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, opt, stat, Position};
use crate::steps::{pack_dice, packed_die, Field, FieldKind};

pub const NR_OF_DICE: usize = 0;
pub const BLOCK_ROLL: usize = 1;
pub const DICE_INDEX: usize = 2;
/// `block_result`: [`result`] + 1, 0 = none.
pub const BLOCK_RESULT: usize = 3;
/// `die_index + 1` (the engine's default is -1).
pub const DIE_INDEX: usize = 4;
/// Bit 0 `successful_dauntless` ([`SUCCESSFUL_DAUNTLESS`]), the re-roll state from [`RR_SHIFT`].
pub const STATE: usize = 5;
pub const SUCCESSFUL_DAUNTLESS: i16 = 1;
pub const RR_SHIFT: u8 = 1;
/// `Entry::phase`: `double_target_strength`.
pub const PH_DOUBLE_TARGET_STRENGTH: u8 = 1 << 0;
/// `Entry::phase`: the step waits for the defender's die: the engine's prompt is the die choice
/// (`AgentPrompt::BlockChoice`) with a negative dice count (`own_choice` false). With
/// [`PH_SKILL_HALF`] and [`PH_OWN_DIE`] it says which of the engine's three prompts the wait is
/// ([`Half`]): none of the three bits is the team re-roll half (`ReRollOffer`). Set at every
/// wait ([`wait_half`], the decline's [`declined_half`]); the die choice clears them. No JSON
/// key: the bridge loads them from the engine's prompt, which the recording keeps (m33).
pub const PH_DEFENDER_DIE: u8 = 1 << 1;
/// `Entry::phase`: the wait is the dialog's skill half (`AgentPrompt::BlockSkillReRoll`, the
/// engine's `skill_offer_asked` just set).
pub const PH_SKILL_HALF: u8 = 1 << 2;
/// `Entry::phase`: the wait is the attacker's own die choice (`BlockChoice`, `own_choice`).
pub const PH_OWN_DIE: u8 = 1 << 3;
/// The three prompt bits.
pub const PH_PROMPT: u8 = PH_DEFENDER_DIE | PH_SKILL_HALF | PH_OWN_DIE;

/// The engine's prompt at a wait of the step (bb2025 Rust splits Java's one block dialog in up
/// to three prompts, asked in this order on the same dice).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Half {
    /// `ReRollOffer` (action BLOCK): the team re-roll half, asked when `team_reroll_option`.
    Team,
    /// `BlockSkillReRoll`: Brawler, Pro, the single-die chain, Savage Blow.
    Skill,
    /// `BlockChoice`: the die, by the attacker (positive count) or the defender.
    Die,
}

/// The [`Half`] the phase bits of a waiting entry name.
pub const fn half_of(e: &Entry) -> Half {
    if e.phase & PH_SKILL_HALF != 0 {
        Half::Skill
    } else if e.phase & (PH_DEFENDER_DIE | PH_OWN_DIE) != 0 {
        Half::Die
    } else {
        Half::Team
    }
}

/// Writes the phase bits of `h` (the die's by the sign of the dice count).
pub fn set_half(e: &mut Entry, h: Half) {
    e.phase &= !PH_PROMPT;
    e.phase |= match h {
        Half::Team => 0,
        Half::Skill => PH_SKILL_HALF,
        Half::Die if e.p[NR_OF_DICE] < 0 => PH_DEFENDER_DIE,
        Half::Die => PH_OWN_DIE,
    };
}

/// `BlockResult`, in the engine's order; the value of a BLOCK_RESULT parameter.
pub mod result {
    pub const SKULL: i32 = 0;
    pub const BOTH_DOWN: i32 = 1;
    pub const PUSHBACK: i32 = 2;
    pub const POW_PUSHBACK: i32 = 3;
    pub const POW: i32 = 4;
}

/// `BlockResult::name` by discriminant + 1; the first entry stands for "none".
pub const RESULT_NAMES: &[&str] = &["", "SKULL", "BOTH DOWN", "PUSHBACK", "POW/PUSH", "POW"];

pub const FIELDS: &[Field] = &[
    Field::new("nrOfDice", NR_OF_DICE, FieldKind::Int, 0),
    Field::new("blockRoll", BLOCK_ROLL, FieldKind::Dice, 0),
    Field::new("diceIndex", DICE_INDEX, FieldKind::Int, 0),
    Field::new("blockResult", BLOCK_RESULT, FieldKind::Names(RESULT_NAMES), 0),
    Field::new("blockDieIndex", DIE_INDEX, FieldKind::Int, 0).plus_one(),
    Field::bit("successfulDauntless", STATE, 0),
    reroll::action_field(STATE, RR_SHIFT),
    // Four bits (the step names eight sources): bits 6 to 9 of STATE.
    Field::new("reRollSource", STATE, FieldKind::Names(SOURCE_NAMES), 0).plus_one().packed(SOURCE_SHIFT, 4),
];

/// The re-roll sources of this step, by index + 1 ([`src`]): its own list, in four bits
/// ([`source`], [`set_source`]; `reroll::source_of` reads only three).
pub const SOURCE_NAMES: &[&str] = &[
    "Team ReRoll",
    "Brawler",
    "Pro",
    "Lord of Chaos",
    "Unstoppable Momentum",
    "Woodland Fury",
    "Working in Tandem",
    "Savage Blow",
    "Hatred",
];
/// The shift of the four source bits in STATE (above the five action bits).
pub const SOURCE_SHIFT: u8 = RR_SHIFT + 5;
const SOURCE_MASK: i16 = 0xf;

/// `reRollSource` values of this step.
pub mod src {
    pub const NONE: i16 = 0;
    /// The engine's "TRR"; the same value as `reroll::source::TEAM`.
    pub const TEAM: i16 = crate::reroll::source::TEAM;
    pub const BRAWLER: i16 = 2;
    pub const PRO: i16 = 3;
    /// The single-die skills of `CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL`, by their `ReRollSource`
    /// names (what the agents answer with and the JSON shows).
    pub const LORD_OF_CHAOS: i16 = 4;
    pub const UNSTOPPABLE_MOMENTUM: i16 = 5;
    pub const WOODLAND_FURY: i16 = 6;
    pub const WORKING_IN_TANDEM: i16 = 7;
    /// `CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL`'s skill.
    pub const SAVAGE_BLOW: i16 = 8;
    /// CLIENT_USE_HATRED's source.
    pub const HATRED: i16 = 9;
}

/// The re-roll source of the STATE word ([`src`]).
#[inline]
pub const fn source(w: i16) -> i16 {
    (w >> SOURCE_SHIFT) & SOURCE_MASK
}

/// Sets the re-roll source of the STATE word.
#[inline]
pub fn set_source(w: &mut i16, v: i16) {
    *w = (*w & !(SOURCE_MASK << SOURCE_SHIFT)) | ((v & SOURCE_MASK) << SOURCE_SHIFT);
}

/// The skill of a single-die source ([`src::LORD_OF_CHAOS`] to [`src::WORKING_IN_TANDEM`]) and
/// of [`src::SAVAGE_BLOW`]: the skill whose class name the engine's `canon_source` gives.
pub const fn skill_of_source(s: i16) -> Option<SkillId> {
    match s {
        src::LORD_OF_CHAOS => Some(SkillId::LordOfChaos),
        src::UNSTOPPABLE_MOMENTUM => Some(SkillId::UnstoppableMomentum),
        src::WOODLAND_FURY => Some(SkillId::WoodlandFury),
        src::WORKING_IN_TANDEM => Some(SkillId::WorkingInTandem),
        src::SAVAGE_BLOW => Some(SkillId::SavageBlow),
        _ => None,
    }
}

/// The dice indexes of `CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL` as `act::USE_MULTI_BLOCK_DICE`
/// carries them: `a` = their number (at most five), `b` = the indexes in their order, three bits
/// each, the first lowest. `None`: more than five, or an index of eight or more.
pub fn pack_indexes(indexes: &[usize]) -> Option<(i16, i16)> {
    if indexes.len() > 5 {
        return None;
    }
    let mut b = 0i16;
    let mut i = 0;
    while i < indexes.len() {
        if indexes[i] >= 8 {
            return None;
        }
        b |= (indexes[i] as i16) << (3 * i);
        i += 1;
    }
    Some((indexes.len() as i16, b))
}
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `block_result_for_roll`.
pub const fn result_for_roll(roll: i32) -> i32 {
    match roll {
        1 => result::SKULL,
        2 => result::BOTH_DOWN,
        5 => result::POW_PUSHBACK,
        6 => result::POW,
        _ => result::PUSHBACK,
    }
}

/// `block_dice_count`.
pub const fn block_dice_count(attacker: i32, defender: i32) -> i32 {
    if attacker > 2 * defender {
        return 3;
    }
    if attacker > defender {
        return 2;
    }
    if 2 * attacker < defender {
        return -3;
    }
    if attacker < defender {
        return -2;
    }
    1
}

/// A player the board shows on his square with tackle zones (`visible` and `has_tacklezones`
/// of `find_block_strength_core`).
fn marks(pos: &Position, s: Slot) -> bool {
    let c = pos.board.coord(s);
    c.is_some() && pos.board.player_at(c) == s && pos.board.state(s).is_some_and(|ps| ps.has_tacklezones())
}

/// `find_block_strength_core`'s same-team clause: either player has `ignoreBlockAssists`.
fn ignores_block_assists(pos: &Position, a: Slot, b: Slot) -> bool {
    pos.players[a as usize].has_prop(prop::IGNORE_BLOCK_ASSISTS) || pos.players[b as usize].has_prop(prop::IGNORE_BLOCK_ASSISTS)
}

/// `ServerUtilPlayer::find_block_strength_of(game, attacker, strength, defender, false)`: the
/// strength with the assists of the attacker's team-mates next to the defender.
pub fn block_strength(pos: &Position, attacker: Slot, strength: i32, defender: Slot) -> i32 {
    let defender_coord = pos.board.coord(defender);
    if defender_coord.is_none() {
        return strength;
    }
    let attacker_home = is_home_slot(attacker);
    let defender_home = is_home_slot(defender);
    // A block on a team-mate (a Ball & Chain player's): no assists when either has
    // `ignoreBlockAssists`; else the loop below, the defender's team marking both sides.
    if attacker_home == defender_home && ignores_block_assists(pos, attacker, defender) {
        return strength;
    }
    // `allows_cancelling_guard(turn_mode) && acting team has the attacker`
    let guard_can_be_cancelled = pos.g.turn_mode != TurnMode::Blitz && pos.is_active_team(attacker);
    let mut total = strength;
    let mut s = 0;
    while s < SLOTS {
        let mate = s as Slot;
        s += 1;
        if mate == attacker || is_home_slot(mate) != attacker_home || !marks(pos, mate) {
            continue;
        }
        let coord = pos.board.coord(mate);
        if !coord.is_adjacent(defender_coord) || pos.board.state(mate).is_some_and(|ps| ps.is_eye_gouged()) {
            continue;
        }
        let mut others = 0;
        let mut canceller = false;
        let mut o = 0;
        while o < SLOTS {
            let opp = o as Slot;
            o += 1;
            if is_home_slot(opp) != defender_home || !marks(pos, opp) || !pos.board.coord(opp).is_adjacent(coord) {
                continue;
            }
            if opp != defender {
                others += 1;
            }
            canceller |= pos.players[opp as usize].has_prop(prop::CANCELS_ASSISTS_BLOCKS_IN_TACKLEZONES);
        }
        let guard = pos.players[mate as usize].has_prop(prop::ASSISTS_BLOCKS_IN_TACKLEZONES);
        if (guard && !(guard_can_be_cancelled && canceller)) || others == 0 {
            total += 1;
        }
    }
    total
}

/// `ServerUtilBlock::total_block_dice` of the acting player against the game's defender.
pub fn total_block_dice(pos: &Position, successful_dauntless: bool, double_target_strength: bool) -> i32 {
    total_block_dice_against(pos, pos.g.defender, successful_dauntless, double_target_strength)
}

/// `ServerUtilBlock::total_block_dice(game, Some(defender), ..)` of the acting player.
pub fn total_block_dice_against(pos: &Position, defender: Slot, successful_dauntless: bool, double_target_strength: bool) -> i32 {
    let attacker = pos.acting.slot;
    let mut attacker_str = if attacker == NO_SLOT { 3 } else { pos.players[attacker as usize].stats[stat::ST] as i32 };
    let defender_str = if defender == NO_SLOT { 3 } else { pos.players[defender as usize].stats[stat::ST] as i32 };
    if successful_dauntless {
        let target = if double_target_strength { 2 * defender_str } else { defender_str };
        if target > attacker_str {
            attacker_str = target;
        }
    }
    if matches!(pos.acting.action, Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove)) {
        if attacker != NO_SLOT && pos.players[attacker as usize].has_prop(prop::ADD_STRENGTH_ON_BLITZ) {
            attacker_str += 1;
        }
        if pos.acting.flag(ap::HAS_MOVED) && defender != NO_SLOT && pos.players[defender as usize].has_prop(prop::WEAKEN_OPPOSING_BLITZER) {
            attacker_str -= 1;
        }
    }
    let both_placed = attacker != NO_SLOT && defender != NO_SLOT && pos.board.coord(attacker).is_some() && pos.board.coord(defender).is_some();
    let (attacker_str, defender_str) = if both_placed {
        (block_strength(pos, attacker, attacker_str, defender), block_strength(pos, defender, defender_str, attacker))
    } else {
        (attacker_str, defender_str)
    };
    let additional = if pos.g.home_playing { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    block_dice_count(attacker_str + additional as i32, defender_str)
}

/// `block_roll[i] = die` when the roll has a die `i` (`get_mut`).
fn replace_die(e: &mut Entry, i: usize, die: i32) {
    let n = e.p[NR_OF_DICE].unsigned_abs() as usize;
    if i >= n || i >= 5 {
        return;
    }
    let shift = 3 * i;
    e.p[BLOCK_ROLL] = (e.p[BLOCK_ROLL] & !(7 << shift)) | (((die & 7) as i16) << shift);
}

/// `handle_implicit_reroll_index`: one block die is drawn; the first die showing the face
/// `face` (Brawler: Both Down) becomes the die index; the die at the die index, if there is
/// one, is replaced.
fn implicit_re_roll<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, face: i32, source: i16) {
    let die = ctx.dice.block_die();
    report_block_re_roll(ctx, &[die], source);
    let n = e.p[NR_OF_DICE].unsigned_abs() as usize;
    let mut i = 0;
    while i < n && i < 5 {
        if result_for_roll(packed_die(e.p[BLOCK_ROLL], i)) == result_for_roll(face) {
            e.p[DIE_INDEX] = i as i16 + 1;
            break;
        }
        i += 1;
    }
    if e.p[DIE_INDEX] > 0 {
        replace_die(e, (e.p[DIE_INDEX] - 1) as usize, die);
    }
}

/// The skill with `canAddBlockDie` among the target selection's used skills, if any. (m37 r6,
/// class a) Two such skills in one set would need the set's order: the skills with the
/// property are one skill and its edition twins (the unit test
/// `the_skills_that_add_a_block_die_are_one_skill`), never both on one player, and the
/// selection records only the acting player's own skills: debug-asserted, the first in skill
/// order taken.
fn add_block_die_skill(used: &crate::state::SkillSet) -> Option<SkillId> {
    let mut found = None;
    let mut i = 0;
    while i < SkillId::COUNT {
        let s = SkillId::ALL[i];
        i += 1;
        if used.has(s) && crate::props::skill_props(s).has(prop::CAN_ADD_BLOCK_DIE) {
            debug_assert!(found.is_none(), "two skills that add a block die in one target selection");
            if found.is_none() {
                found = Some(s);
            }
        }
    }
    found
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    run(ctx, e, fx, None)
}

/// [`roll_pass`], and at the wait it ends in the engine's prompt ([`wait_half`]).
fn run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, multi: Option<(i16, i16)>) -> Flow {
    let flow = roll_pass(ctx, e, fx, multi);
    if flow != Flow::Continue {
        return flow;
    }
    match wait_half(&ctx.pos, e) {
        Some(h) => set_half(e, h),
        // (m37 r7, class a) `wait_half` is total: `skill_half` always answers
        // (`only_skill_with` always answers since m37).
        None => {
            debug_assert!(false, "BlockRoll: wait_half undecided");
            return Flow::Unported;
        }
    }
    // (F17.1) `showBlockRollDialog`'s `ReportBlockRoll`: the team that chooses (the defender's
    // when the dialog names it, `block_roll_report_team`) and the dice.
    if D::RECORDS {
        // The dialog's re-roll options (`dialog_has_re_roll_option`, no source held) count the
        // acting player's Team Mascot, which no prompt of the engine offers: with it the report
        // names the attacker's team though the defender picks the die.
        let mascot = source(e.p[STATE]) == src::NONE && reroll::mascot_available(&ctx.pos, ctx.pos.acting.slot);
        // So does the Hatred re-roll (`evaluateHatredAvailability`), offered by the dialog and by
        // no prompt half (CLIENT_USE_HATRED is answered at any wait).
        let hatred = hatred_offered(&ctx.pos, e).unwrap_or(false);
        // And an unused SINGLE_DIE re-roll source of the acting player (`source_for("SINGLE_DIE")`:
        // Halfling Luck, Thinking Man's Troll, Consummate Professional), in the dialog's
        // `actionToSource` but in no prompt half.
        let single_die = source(e.p[STATE]) == src::NONE && {
            let s = ctx.pos.acting.slot;
            s != NO_SLOT
                && (s as usize) < SLOTS
                && (matches!(reroll::unused_single_die_skill(&ctx.pos, s), Ok(Some(_)))
                    || (ctx.pos.players[s as usize].has_skill(SkillId::ConsummateProfessional)
                        && !ctx.pos.used[s as usize].has(SkillId::ConsummateProfessional)))
        };
        // Past the fresh roll (a re-roll source held, or the dice re-shown after a decline) the
        // dialog lists no re-roll (`showBlockRollDialog(noReRollUsed)`, its properties built only
        // without a source; re-shown without one, `noReRollUsed` is true): the defender picks
        // whenever the dice are against.
        let fresh = source(e.p[STATE]) == src::NONE && reroll::action_of(e.p[STATE], RR_SHIFT) != action::BLOCK;
        let defender_picks = if fresh {
            e.phase & PH_DEFENDER_DIE != 0 && !mascot && !hatred && !single_die
        } else {
            e.p[NR_OF_DICE] < 0
        };
        let home_chooses = ctx.pos.g.home_playing != defender_picks;
        let n = (e.p[NR_OF_DICE].unsigned_abs() as i8).min(5);
        ctx.dice.report(Rep::BlockRoll { home_chooses, dice: e.p[BLOCK_ROLL], n });
        // Its `DialogBlockRollPropertiesParameter`, the timer stopped for dice against.
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::BLOCK_ROLL_PROPERTIES, e.p[NR_OF_DICE] < 0);
    }
    Flow::Continue
}

/// (F17.1) `ReportBlock` of a roll pass that rolls (`do_roll`): the defender.
#[inline(always)]
fn report_block<D: Dice>(ctx: &mut Ctx<D>) {
    if D::RECORDS && ctx.pos.g.defender != NO_SLOT {
        let defender = ctx.pos.g.defender;
        ctx.dice.report(Rep::Block { defender });
    }
}

/// (F17.1) `ReportBlockReRoll`: the dice drawn, the acting player, the step's source.
#[inline(always)]
fn report_block_re_roll<D: Dice>(ctx: &mut Ctx<D>, dice: &[i32], source: i16) {
    if D::RECORDS {
        let slot = ctx.pos.acting.slot;
        ctx.dice.report(Rep::BlockReRoll { slot, dice: pack_dice(dice), n: dice.len() as i8, source: source as i8 });
    }
}

/// The engine's prompt at the wait a run of the step ends in (bb2025 `execute_step`): with a
/// re-roll source held, the die (`after_team_reroll_prompt` lists no skill once a source is
/// set); on the re-show of a declined-and-run-again re-roll (re-rolled action BLOCK, no source),
/// the skill half when it has options, else the die; after a fresh roll the team re-roll half
/// when `team_reroll_option` (`UtilServerReRoll::is_team_re_roll_available`, no mascot), else
/// as the re-show. `None`: not decided here.
pub fn wait_half(pos: &Position, e: &Entry) -> Option<Half> {
    let w = e.p[STATE];
    if source(w) != src::NONE {
        return Some(Half::Die);
    }
    if reroll::action_of(w, RR_SHIFT) != action::BLOCK {
        let slot = pos.acting.slot;
        if slot != NO_SLOT && (slot as usize) < SLOTS && reroll::team_available(pos, slot).unwrap_or(false) {
            return Some(Half::Team);
        }
    }
    Some(if skill_half(pos, e)? { Half::Skill } else { Half::Die })
}

/// The engine's prompt after CLIENT_USE_RE_ROLL(false) at a wait in `was` (the source cleared
/// unless the skill half was asked, then `after_team_reroll_prompt`): from the skill half the
/// die; from the die with no source held the die (the skill half was asked before it exactly
/// when it has options, see below); else the skill half when it has options, else the die. At
/// a die choice with no source held the engine's `skill_offer_asked` is true exactly when the
/// skill half has options: it reaches that prompt either through the skill half's decline
/// (options) or through `after_team_reroll_prompt` finding none. `held`: a re-roll source was
/// held before the decline. `None`: not decided here.
pub fn declined_half(pos: &Position, e: &Entry, was: Half, held: bool) -> Option<Half> {
    match was {
        Half::Skill => Some(Half::Die),
        Half::Die if !held => Some(Half::Die),
        _ => Some(if skill_half(pos, e)? { Half::Skill } else { Half::Die }),
    }
}

/// bb2025 `after_team_reroll_prompt`'s test with no source held: `skill_reroll_options` (Brawler
/// on a Both Down outside a blitz with the option or Brawler unused and the SINGLE_BOTH_DOWN
/// source unused; Pro, the first unused SINGLE_DIE_PER_ACTIVATION source) or
/// `explicit_die_options` (the single-block-die chain: would be knocked down, during a blitz,
/// once per period, Working in Tandem; an unused MULTI_BLOCK_DICE source, Savage Blow). "Would
/// be knocked down" (`blockWouldKnockDownAttacker`) is any die with the defender choosing, all
/// dice otherwise. `None`: not decided (several skills with the Brawler property).
pub fn skill_half(pos: &Position, e: &Entry) -> Option<bool> {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || slot as usize >= SLOTS {
        return Some(false);
    }
    let p = &pos.players[slot as usize];
    let unused = |s: SkillId| p.has_skill(s) && !pos.used[slot as usize].has(s) && !pos.acting.used_skills.has(s);
    let unused_with = |pr: crate::props::Prop| {
        if !p.has_prop(pr) {
            return false;
        }
        let mut i = 0;
        while i < SkillId::COUNT {
            let s = SkillId::ALL[i];
            i += 1;
            if unused(s) && crate::props::skill_props(s).has(pr) {
                return true;
            }
        }
        false
    };
    let blitzing = crate::steps::pushback::is_blitzing(pos.acting.action);
    let n = (e.p[NR_OF_DICE].unsigned_abs() as usize).min(5);
    let safe = p.has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN)
        || p.has_prop(prop::CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN)
        || (blitzing && p.has_prop(prop::CAN_CONVERT_BOTH_DOWN_TO_PUSH));
    let (mut any, mut all, mut both_down) = (false, n > 0, false);
    let mut i = 0;
    while i < n {
        let r = result_for_roll(packed_die(e.p[BLOCK_ROLL], i));
        both_down |= r == result::BOTH_DOWN;
        let knocks = r == result::SKULL || (r == result::BOTH_DOWN && !safe);
        any |= knocks;
        all &= knocks;
        i += 1;
    }
    let knocked_down = if e.p[NR_OF_DICE] < 0 { any } else { all };
    let d = pos.g.defender;
    let tandem = p.tandem == crate::state::tandem::BLOCK
        && d != NO_SLOT
        && (d as usize) < SLOTS
        && crate::injury::partner_marks_defender_with(pos, d, SkillId::WorkingInTandem);
    let single = (knocked_down && unused_with(prop::CAN_REROLL_SINGLE_BLOCK_DIE_WHEN_WOULD_BE_KNOCKED_DOWN))
        || (blitzing && unused_with(prop::CAN_REROLL_SINGLE_BLOCK_DIE_DURING_BLITZ))
        || unused_with(prop::CAN_REROLL_SINGLE_BLOCK_DIE_ONCE_PER_PERIOD)
        || (tandem && unused_with(prop::CAN_REROLL_SINGLE_BLOCK_DIE_WHEN_PARTNER_IS_MARKING));
    if single || unused(SkillId::SavageBlow) || unused(SkillId::Pro) {
        return Some(true);
    }
    if p.has_prop(prop::CAN_REROLL_SINGLE_BOTH_DOWN) {
        let brawler = reroll::only_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_BOTH_DOWN).flatten();
        let allowed = !blitzing && (pos.g.options & opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS != 0 || brawler.is_some_and(unused));
        if allowed && both_down && unused(SkillId::Brawler) {
            return Some(true);
        }
    }
    Some(false)
}

/// (12-30) Whether the block dialog offers the Hatred re-roll (`evaluateHatredAvailability`, in
/// `StepBlockRoll`'s `actionToSource`): no source held, the acting player's `canRerollSingleSkull`
/// skill unused, a Skull among the dice, a defender with a hated keyword. `None`: a hated
/// keyword not held (not decided). The client sends CLIENT_USE_HATRED only for that offer
/// (`DialogBlockRollPropertiesHandler.dialogClosed`, the HATRED source, :99-100).
pub fn hatred_offered(pos: &Position, e: &Entry) -> Option<bool> {
    let slot = pos.acting.slot;
    let d = pos.g.defender;
    if source(e.p[STATE]) != src::NONE || slot == NO_SLOT || slot as usize >= SLOTS || d == NO_SLOT || d as usize >= SLOTS {
        return Some(false);
    }
    let p = &pos.players[slot as usize];
    let unused = p.has_skill(SkillId::Hatred) && !pos.used[slot as usize].has(SkillId::Hatred) && !pos.acting.used_skills.has(SkillId::Hatred);
    let n = (e.p[NR_OF_DICE].unsigned_abs() as usize).min(5);
    let skull = (0..n).any(|i| result_for_roll(packed_die(e.p[BLOCK_ROLL], i)) == result::SKULL);
    if !(p.has_prop(prop::CAN_REROLL_SINGLE_SKULL) && skull && unused) {
        return Some(false);
    }
    p.hatred_of(&pos.players[d as usize])
}

/// `execute_step`. `multi`: the dice indexes of the `CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL` this
/// pass answers ([`pack_indexes`]); the engine keeps them in `dice_indexes`, which its JSON does
/// not show, so a later pass with the Savage Blow source and without them is not decided here
/// unless the re-roll cannot work.
fn roll_pass<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, multi: Option<(i16, i16)>) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[BLOCK_RESULT] != 0 {
        if pos.g.home_playing {
            pos.g.home_additional_assists = 0;
        } else {
            pos.g.away_additional_assists = 0;
        }
        // The same assist as the playing team's turn data holds it.
        pos.turn[!pos.g.home_playing as usize].cheering_fans_block_assist = 0;
        fx.publish(ParamKey::NrOfDice, e.p[NR_OF_DICE] as i32);
        fx.publish(ParamKey::BlockRoll, e.p[BLOCK_ROLL] as i32);
        fx.publish(ParamKey::DiceIndex, e.p[DICE_INDEX] as i32);
        fx.publish(ParamKey::BlockResult, e.p[BLOCK_RESULT] as i32 - 1);
        // (F17.1) The dice of `ReportBlockChoice`, which BlockChoice reports (it does not hold
        // them): an item record, joined to that report.
        if D::RECORDS {
            ctx.dice.report(Rep::BlockChoiceDice { dice: e.p[BLOCK_ROLL] });
        }
        return Flow::Next;
    }
    if reroll::action_of(e.p[STATE], RR_SHIFT) == action::BLOCK {
        // `use_reroll` with the held source; when it does not work the dice stay and the dialog
        // is shown again.
        let slot = pos.acting.slot;
        let consumed = match source(e.p[STATE]) {
            src::NONE => false,
            // `use_reroll` (the skill branch), then `handle_initial_roll_and_reroll_with_
            // explicit_selection`'s single-die arm: one die in place of the die at the index,
            // the skill marked used.
            s @ (src::LORD_OF_CHAOS | src::UNSTOPPABLE_MOMENTUM | src::WOODLAND_FURY | src::WORKING_IN_TANDEM) => {
                let Some(skill) = skill_of_source(s) else { return Flow::Unported };
                // (The dice count is computed first when it is not set; never so here.) (m37,
                // class a) A block has an acting player, and the dice were rolled (and counted)
                // before any re-roll: the dice stay.
                if slot == NO_SLOT || e.p[NR_OF_DICE] == 0 {
                    debug_assert!(false, "BlockRoll re-roll without an acting player or dice");
                    return Flow::Continue;
                }
                if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, skill)) {
                    return Flow::Continue;
                }
                report_block(ctx);
                if e.p[DIE_INDEX] > 0 {
                    let die = ctx.dice.block_die();
                    report_block_re_roll(ctx, &[die], s);
                    // The skill by its class name among the player's skills.
                    if ctx.pos.players[slot as usize].has_skill(skill) {
                        reroll::mark_skill_used(&mut ctx.pos, slot, skill);
                    }
                    replace_die(e, (e.p[DIE_INDEX] - 1) as usize, die);
                }
                return Flow::Continue;
            }
            // The multi-dice arm: Savage Blow (`canReRollAnyNumberOfBlockDice`) marked used and
            // one die for each index, in order; no index: a fresh roll of all the dice.
            src::SAVAGE_BLOW => {
                if slot == NO_SLOT || e.p[NR_OF_DICE] == 0 {
                    debug_assert!(false, "BlockRoll re-roll without an acting player or dice");
                    return Flow::Continue;
                }
                let Some((count, indexes)) = multi else {
                    // The indexes are not held: decided only when the re-roll cannot work (a
                    // tracked Savage Blow already used: `use_reroll` fails, the dice stay).
                    // (m37, class a) Only `command`'s USE_MULTI_BLOCK_DICE runs this source with
                    // its indexes; every other command sets a source of its own or answers with
                    // the result (which returns above), and no step is pushed above this one, so
                    // a pass without them is never run in play: a debug assertion, the dice stay.
                    let skill = SkillId::SavageBlow;
                    if !(reroll::tracked(skill) && pos.players[slot as usize].has_skill(skill) && pos.used[slot as usize].has(skill)) {
                        debug_assert!(false, "BlockRoll: a Savage Blow pass without its dice indexes");
                        return Flow::Continue;
                    }
                    return match reroll::use_skill(pos, &mut ctx.dice, slot, skill) {
                        Some(false) => Flow::Continue,
                        _ => {
                            debug_assert!(false, "BlockRoll: a Savage Blow pass without its dice indexes");
                            Flow::Continue
                        }
                    };
                };
                // The skill the arm marks, looked up before anything changes.
                let marked = reroll::only_skill_with(pos, slot, prop::CAN_RE_ROLL_ANY_NUMBER_OF_BLOCK_DICE).flatten();
                if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, SkillId::SavageBlow)) {
                    return Flow::Continue;
                }
                report_block(ctx);
                if count == 0 {
                    // `rollBlockDice(fNrOfDice)`.
                    let n = e.p[NR_OF_DICE].unsigned_abs() as usize;
                    let n = if n > 5 { 5 } else { n };
                    let mut dice = [0i32; 5];
                    let mut i = 0;
                    while i < n {
                        dice[i] = ctx.dice.block_die();
                        i += 1;
                    }
                    e.p[BLOCK_ROLL] = pack_dice(&dice[..n]);
                    return Flow::Continue;
                }
                if let Some(s) = marked {
                    reroll::mark_skill_used(&mut ctx.pos, slot, s);
                }
                let mut dice = [0i32; 5];
                let mut i = 0;
                while i < count as usize && i < 5 {
                    dice[i] = ctx.dice.block_die();
                    i += 1;
                }
                report_block_re_roll(ctx, &dice[..(count as usize).min(5)], src::SAVAGE_BLOW);
                let mut i = 0;
                while i < count as usize && i < 5 {
                    replace_die(e, ((indexes >> (3 * i)) & 7) as usize, dice[i]);
                    i += 1;
                }
                return Flow::Continue;
            }
            // (`use_team` is always `Some` since m37.)
            src::TEAM => reroll::use_team(pos, &mut ctx.dice, slot).unwrap_or(false),
            src::BRAWLER => {
                if slot == NO_SLOT {
                    debug_assert!(false, "BlockRoll re-roll without an acting player or dice");
                    return Flow::Continue;
                }
                // The skill the Brawler arm marks, looked up before anything changes.
                let marked = reroll::only_skill_with(pos, slot, prop::CAN_REROLL_SINGLE_BOTH_DOWN).flatten();
                if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, SkillId::Brawler)) {
                    return Flow::Continue;
                }
                if let Some(s) = marked {
                    if pos.g.options & opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS == 0 {
                        reroll::mark_skill_used(pos, slot, s);
                    }
                }
                report_block(ctx);
                implicit_re_roll(ctx, e, 2, src::BRAWLER);
                return Flow::Continue;
            }
            // `use_reroll` (the skill branch: Hatred is of REGULAR usage, nothing is marked),
            // then `handle_implicit_reroll_index(Skull)`.
            src::HATRED => {
                if slot == NO_SLOT {
                    debug_assert!(false, "BlockRoll re-roll without an acting player or dice");
                    return Flow::Continue;
                }
                if !super::re_rolled(reroll::use_skill(pos, &mut ctx.dice, slot, SkillId::Hatred)) {
                    return Flow::Continue;
                }
                report_block(ctx);
                implicit_re_roll(ctx, e, 1, src::HATRED);
                return Flow::Continue;
            }
            src::PRO => {
                if slot == NO_SLOT {
                    debug_assert!(false, "BlockRoll re-roll without an acting player or dice");
                    return Flow::Continue;
                }
                let marked = reroll::only_skill_with(pos, slot, prop::CAN_REROLL_ONCE_PER_TURN).flatten();
                if !super::re_rolled(reroll::use_pro(pos, &mut ctx.dice, slot)) {
                    return Flow::Continue;
                }
                report_block(ctx);
                // `handle_initial_roll_and_reroll_with_explicit_selection`, the Pro arm.
                if let Some(s) = marked {
                    reroll::mark_skill_used(&mut ctx.pos, slot, s);
                }
                let die = ctx.dice.block_die();
                report_block_re_roll(ctx, &[die], src::PRO);
                if e.p[DIE_INDEX] > 0 {
                    replace_die(e, (e.p[DIE_INDEX] - 1) as usize, die);
                }
                return Flow::Continue;
            }
            // (m37, class a) `command` sets only the sources above (TEAM to HATRED): a stored
            // value past them is a debug assertion; the dice stay.
            _ => {
                debug_assert!(false, "BlockRoll: re-roll source {}", source(e.p[STATE]));
                return Flow::Continue;
            }
        };
        if !consumed {
            return Flow::Continue;
        }
    }
    report_block(ctx);
    let pos = &mut ctx.pos;
    if e.p[NR_OF_DICE] == 0 {
        // (A block on a team-mate counts the assists as `find_block_strength_core` does: both
        // sides' "opponents" are the defender's team, which is the attacker's; `block_strength`.)
        // The target selection's `canAddBlockDie` skill (`selection_state_add_block_die_skill`).
        let add_die = match pos.target {
            None => None,
            Some(t) => add_block_die_skill(&t.used_skills),
        };
        let dauntless = e.p[STATE] & SUCCESSFUL_DAUNTLESS != 0;
        e.p[NR_OF_DICE] = total_block_dice(pos, dauntless, e.phase & PH_DOUBLE_TARGET_STRENGTH != 0) as i16;
        // One more die on a block of one or two dice, and only then the skill is marked used.
        if let Some(s) = add_die {
            if e.p[NR_OF_DICE] == 1 || e.p[NR_OF_DICE] == 2 {
                e.p[NR_OF_DICE] += 1;
                let slot = pos.acting.slot;
                if slot != NO_SLOT {
                    reroll::mark_skill_used(pos, slot, s);
                }
            }
        }
    }
    let n = e.p[NR_OF_DICE].unsigned_abs() as usize;
    let mut dice = [0i32; 5];
    let n = if n > dice.len() { dice.len() } else { n };
    let mut i = 0;
    while i < n {
        dice[i] = ctx.dice.block_die();
        i += 1;
    }
    e.p[BLOCK_ROLL] = pack_dice(&dice[..n]);
    // The dialog: re-roll offers and the die choice, all answered on this step.
    Flow::Continue
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::BLOCK_CHOICE => {
            if a.a < 0 {
                return Flow::Unported;
            }
            e.p[DICE_INDEX] = a.a;
            e.phase &= !PH_PROMPT;
            let roll = packed_die(e.p[BLOCK_ROLL], a.a as usize);
            if roll != 0 {
                e.p[BLOCK_RESULT] = result_for_roll(roll) as i16 + 1;
            }
            start(ctx, e, fx)
        }
        // The decline returns to the dialog. It clears the source unless the dialog's skill half
        // was asked; that half is asked only while no source is held (`skill_reroll_options`,
        // `explicit_die_options`), so a held source is always cleared. The next prompt is
        // `after_team_reroll_prompt`'s ([`declined_half`]).
        act::DECLINE_RE_ROLL => {
            let held = source(e.p[STATE]) != src::NONE;
            set_source(&mut e.p[STATE], src::NONE);
            match declined_half(&ctx.pos, e, half_of(e), held) {
                Some(h) => set_half(e, h),
                None => return Flow::Unported,
            }
            Flow::Continue
        }
        // A bare accept: the re-rolled action BLOCK with the team re-roll as its source.
        act::USE_RE_ROLL => {
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], src::TEAM);
            start(ctx, e, fx)
        }
        // CLIENT_USE_BRAWLER: the source "Brawler", the re-rolled action BLOCK.
        act::USE_BRAWLER => {
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], src::BRAWLER);
            start(ctx, e, fx)
        }
        // CLIENT_USE_HATRED: the source "Hatred", the re-rolled action BLOCK.
        act::USE_HATRED => {
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], src::HATRED);
            start(ctx, e, fx)
        }
        // CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK with no named source: "Pro", the die index.
        act::USE_PRO_BLOCK => {
            if a.a < 0 || a.a >= i16::MAX {
                return Flow::Unported;
            }
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], src::PRO);
            e.p[DIE_INDEX] = a.a + 1;
            start(ctx, e, fx)
        }
        // CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL: the source the command names (one of the four
        // single-die skills), the die index, the re-rolled action BLOCK.
        act::USE_SINGLE_BLOCK_DIE => {
            if a.a < 0 || a.a >= i16::MAX || !(src::LORD_OF_CHAOS..=src::WORKING_IN_TANDEM).contains(&a.b) {
                return Flow::Unported;
            }
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], a.b);
            e.p[DIE_INDEX] = a.a + 1;
            start(ctx, e, fx)
        }
        // CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL: the source is the name of the acting player's
        // `canReRollAnyNumberOfBlockDice` skill; without one the engine changes nothing and runs
        // again (not decided here).
        act::USE_MULTI_BLOCK_DICE => {
            let slot = ctx.pos.acting.slot;
            if slot == NO_SLOT
                || !(0..=5).contains(&a.a)
                || reroll::only_skill_with(&ctx.pos, slot, prop::CAN_RE_ROLL_ANY_NUMBER_OF_BLOCK_DICE) != Some(Some(SkillId::SavageBlow))
            {
                return Flow::Unported;
            }
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
            set_source(&mut e.p[STATE], src::SAVAGE_BLOW);
            run(ctx, e, fx, Some((a.a, a.b)))
        }
        _ => Flow::Unported,
    }
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::SuccessfulDauntless => {
            e.p[STATE] = (e.p[STATE] & !SUCCESSFUL_DAUNTLESS) | (p.v != 0) as i16;
        }
        ParamKey::DoubleTargetStrength => {
            if p.v != 0 {
                e.phase |= PH_DOUBLE_TARGET_STRENGTH;
            } else {
                e.phase &= !PH_DOUBLE_TARGET_STRENGTH;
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
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BLOCKED, MOVING, PRONE, STANDING};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const MATE: Slot = 2;
    const DEF: Slot = 40;
    const DEF_MATE: Slot = 41;

    /// The attacker (ST 3) on (5, 5) blocks the defender (ST 3) on (6, 5).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        for s in [ATT, MATE, DEF, DEF_MATE] {
            pos.players[s as usize].stats[stat::ST] = 3;
        }
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(BLOCKED | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(7), path: Path::EMPTY }
    }

    fn place(c: &mut Ctx<SeededDice>, s: Slot, x: i8, y: i8) {
        c.pos.board.set_coord(s, Coord::new(x, y));
        c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    fn skill(c: &mut Ctx<SeededDice>, s: Slot, id: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[s as usize].set_skills(skills);
    }

    fn dice(c: &Ctx<SeededDice>) -> i32 {
        total_block_dice(&c.pos, false, false)
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    /// PH_DEFENDER_DIE: set at a wait whose dialog names the defender's team (two dice against,
    /// nothing listed for the attacker), kept by the decline (no dialog is shown), cleared by the
    /// die choice; not set with a team re-roll in the bank (the attacker's dialog) or a positive
    /// count.
    #[test]
    fn the_defender_die_bit_follows_the_dialog() {
        let against = |rerolls: i8| {
            let mut c = game();
            place(&mut c, DEF_MATE, 4, 5);
            c.pos.turn[0].rerolls = rerolls;
            c
        };
        let mut c = against(0);
        let mut e = Entry::new(StepId::BlockRoll);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[NR_OF_DICE], e.phase & PH_DEFENDER_DIE), (-2, PH_DEFENDER_DIE));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(e.phase & PH_DEFENDER_DIE, PH_DEFENDER_DIE);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(e.phase & PH_DEFENDER_DIE, 0);
        // A team re-roll: the attacker's dialog; used, the re-shown dialog is the defender's.
        let mut c = against(1);
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.phase & PH_DEFENDER_DIE, 0);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.phase & PH_DEFENDER_DIE, PH_DEFENDER_DIE);
        // One die for the attacker: never.
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[NR_OF_DICE], e.phase & PH_DEFENDER_DIE), (1, 0));
    }

    /// The engine's prompt halves (bb2025 `execute_step`, `after_team_reroll_prompt`,
    /// `handle_command` for CLIENT_USE_RE_ROLL(false)): a team re-roll in the bank asks the
    /// team half first; declined, the skill half when Pro is unused, then the die; with no
    /// skill option the die at once. The phase bits name the half.
    #[test]
    fn the_prompt_halves_follow_the_engine() {
        let decline = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        c.pos.turn[0].rerolls = 1;
        skill(&mut c, ATT, SkillId::Pro);
        let mut e = Entry::new(StepId::BlockRoll);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Team);
        assert_eq!(e.phase & PH_PROMPT, 0);
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Skill);
        assert_eq!(e.phase & PH_PROMPT, PH_SKILL_HALF);
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Die);
        assert_eq!(e.phase & PH_PROMPT, PH_OWN_DIE);
        // The die choice clears the bits.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(e.phase & PH_PROMPT, 0);
        // No skill option: from the team half straight to the die.
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        c.pos.turn[0].rerolls = 1;
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Team);
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Die);
        // No team re-roll, Pro unused: the skill half first.
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        skill(&mut c, ATT, SkillId::Pro);
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(half_of(&e), Half::Skill);
        // `declined_half` itself: the skill half and the die without a source go to the die; a
        // die with a source held (a failed re-roll) asks the skill half again while it has
        // options.
        assert_eq!(declined_half(&c.pos, &e, Half::Skill, false), Some(Half::Die));
        assert_eq!(declined_half(&c.pos, &e, Half::Die, false), Some(Half::Die));
        assert_eq!(declined_half(&c.pos, &e, Half::Die, true), Some(Half::Skill));
        assert_eq!(declined_half(&c.pos, &e, Half::Team, false), Some(Half::Skill));
    }

    /// mechanics/block.rs tests: the count from the two totals.
    #[test]
    fn the_dice_count_follows_the_strengths() {
        assert_eq!(block_dice_count(3, 3), 1);
        assert_eq!(block_dice_count(4, 3), 2);
        assert_eq!(block_dice_count(7, 3), 3);
        assert_eq!(block_dice_count(6, 3), 2);
        assert_eq!(block_dice_count(3, 4), -2);
        assert_eq!(block_dice_count(3, 6), -2);
        assert_eq!(block_dice_count(3, 7), -3);
        assert_eq!([1, 2, 3, 4, 5, 6].map(result_for_roll), [0, 1, 2, 2, 3, 4]);
    }

    /// server_util_player.rs tests: an unmarked team-mate next to the defender assists; a
    /// marked one does not, unless he has Guard; a prone or confused one never.
    #[test]
    fn assists_count_as_in_the_engine() {
        let mut c = game();
        assert_eq!(dice(&c), 1);
        place(&mut c, MATE, 7, 5);
        assert_eq!(dice(&c), 2);
        // The defender's team-mate marks the assister: no assist; he does not reach the
        // attacker, so he gives none either.
        place(&mut c, DEF_MATE, 8, 5);
        assert_eq!(dice(&c), 1);
        skill(&mut c, MATE, SkillId::Guard);
        assert_eq!(dice(&c), 2);
        // Next to the attacker and unmarked by anyone but him: a defensive assist.
        let mut c = game();
        place(&mut c, DEF_MATE, 4, 5);
        assert_eq!(dice(&c), -2);
        c.pos.board.set_state(DEF_MATE, PState(PRONE));
        assert_eq!(dice(&c), 1);
        c.pos.board.set_state(DEF_MATE, PState(STANDING | BIT_CONFUSED));
        assert_eq!(dice(&c), 1);
        // The strengths and the additional assists of the playing team.
        let mut c = game();
        c.pos.players[ATT as usize].stats[stat::ST] = 7;
        assert_eq!(dice(&c), 3);
        c.pos.players[ATT as usize].stats[stat::ST] = 2;
        assert_eq!(dice(&c), -2);
        c.pos.g.home_additional_assists = 1;
        assert_eq!(dice(&c), 1);
        c.pos.g.home_additional_assists = 0;
        c.pos.g.away_additional_assists = 1;
        assert_eq!(dice(&c), -2);
        // A successful Dauntless lifts the attacker to the defender's strength.
        assert_eq!(total_block_dice(&c.pos, true, false), 1);
        assert_eq!(total_block_dice(&c.pos, true, true), 2);
    }

    /// Horns on a blitz, and the defender's counter once the blitzer has moved.
    #[test]
    fn a_blitz_counts_horns() {
        let mut c = game();
        skill(&mut c, ATT, SkillId::Horns);
        assert_eq!(dice(&c), 1);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(dice(&c), 2);
    }

    /// `first_execution_rolls_dice_and_returns_continue`, `block_choice_command_selects_die`,
    /// `block_result_set_publishes_and_goes_next`.
    #[test]
    fn the_roll_waits_and_the_choice_publishes() {
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        c.pos.g.home_additional_assists = 1;
        c.pos.turn[0].cheering_fans_block_assist = 1;
        c.pos.turn[1].cheering_fans_block_assist = 1;
        let mut e = Entry::new(StepId::BlockRoll);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(c.dice.calls, 2);
        assert_eq!(e.p[NR_OF_DICE], 2);
        let mut twin = SeededDice::new(7);
        let rolled = [twin.block_die(), twin.block_die()];
        assert_eq!(e.p[BLOCK_ROLL], pack_dice(&rolled));
        assert_eq!((e.p[DICE_INDEX], e.p[BLOCK_RESULT], e.p[DIE_INDEX]), (0, 0, 0));
        assert!(published(&fx).is_empty());
        // A declined re-roll changes nothing.
        let waiting = e;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(e, waiting);
        assert_eq!(c.pos.g.home_additional_assists, 1);
        // The second die is chosen.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 1, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 2);
        assert_eq!(c.pos.g.home_additional_assists, 0);
        // step_block_roll.rs `execute_step` (CHEERING_FANS_IN_TURN_DATA): the playing team's.
        assert_eq!((c.pos.turn[0].cheering_fans_block_assist, c.pos.turn[1].cheering_fans_block_assist), (0, 1));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::NrOfDice, 2),
                (ParamKey::BlockRoll, pack_dice(&rolled) as i32),
                (ParamKey::DiceIndex, 1),
                (ParamKey::BlockResult, result_for_roll(rolled[1])),
            ]
        );
        // Any other command is unported.
        assert_eq!(command(&mut c, &mut Entry::new(StepId::BlockRoll), &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    /// engine: step_block_roll.rs::declining_keeps_the_same_dice_and_asks_for_the_die
    #[test]
    fn a_decline_with_a_team_re_roll_keeps_the_dice_and_the_bank() {
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        c.pos.turn[0].rerolls = 2;
        let mut e = Entry::new(StepId::BlockRoll);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let (rolled, calls) = (e.p[BLOCK_ROLL], c.dice.calls);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!((e.p[BLOCK_ROLL], c.dice.calls, c.pos.turn[0].rerolls), (rolled, calls, 2));
        assert!(published(&fx).is_empty(), "the die is still to be chosen");
    }

    fn state(e: &Entry) -> (i16, i16) {
        (reroll::action_of(e.p[STATE], RR_SHIFT), source(e.p[STATE]))
    }

    /// The accepted team re-roll: the bank loses one and the same number of dice is rolled
    /// afresh; the die choice then publishes the new dice. Without a re-roll in the bank the
    /// dice stay.
    #[test]
    fn the_team_re_roll_rolls_the_dice_again() {
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        let mut c = game();
        place(&mut c, MATE, 7, 5);
        c.pos.turn[0].rerolls = 2;
        let mut e = Entry::new(StepId::BlockRoll);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut twin = SeededDice::new(7);
        let first = [twin.block_die(), twin.block_die()];
        let second = [twin.block_die(), twin.block_die()];
        assert_eq!((e.p[BLOCK_ROLL], state(&e)), (pack_dice(&first), (0, 0)));
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Continue);
        assert_eq!((c.dice.calls, c.pos.turn[0].rerolls), (4, 1));
        assert_eq!((e.p[NR_OF_DICE], e.p[BLOCK_ROLL]), (2, pack_dice(&second)));
        assert_eq!(state(&e), (action::BLOCK, src::TEAM));
        assert!(published(&fx).is_empty());
        // step_block_roll.rs `handle_command` (UseReRoll false): a decline with the source held
        // (no skill half is asked then) clears the source, draws nothing and waits.
        let mut declined = e;
        let calls = c.dice.calls;
        assert_eq!(command(&mut c, &mut declined, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!((state(&declined), declined.p[BLOCK_ROLL], c.dice.calls), ((action::BLOCK, src::NONE), e.p[BLOCK_ROLL], calls));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx)[1], (ParamKey::BlockRoll, pack_dice(&second) as i32));
        assert_eq!(published(&fx)[3], (ParamKey::BlockResult, result_for_roll(second[0])));
        // No re-roll in the bank: nothing is spent or drawn, the dice stay, the source is kept.
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let rolled = e.p[BLOCK_ROLL];
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Continue);
        assert_eq!((c.dice.calls, c.pos.turn[0].rerolls, e.p[BLOCK_ROLL]), (1, 0, rolled));
        assert_eq!(state(&e), (action::BLOCK, src::TEAM));
        // A Loner rolls for the re-roll after the bank is charged: one die more than the block
        // dice when he fails (the dice stay), the block dice again when he passes.
        let mut c = game();
        skill(&mut c, ATT, SkillId::Loner);
        c.pos.players[ATT as usize].loner = 4;
        c.pos.turn[0].rerolls = 1;
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let rolled = e.p[BLOCK_ROLL];
        let mut twin = SeededDice::new(7);
        twin.block_die();
        let loner = twin.d6(crate::dice::RollKind::Other);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Continue);
        assert_eq!(c.pos.turn[0].rerolls, 0);
        if loner >= 4 {
            assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (3, pack_dice(&[twin.block_die()])));
        } else {
            assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (2, rolled));
        }
    }

    /// (m37, class a) A source this step does not name is never stored (`command` sets the
    /// named ones, the bridge loads `reRollSource` by name): a debug assertion.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "re-roll source")]
    fn an_unnamed_source_is_a_debug_assertion() {
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, 3);
        reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
        set_source(&mut e.p[STATE], src::HATRED + 1);
        start(&mut c, &mut e, &mut Box::new(Fx::new()));
    }

    /// engine: step_block_roll.rs::hatred_finds_skull_die_and_rerolls_it,
    /// `hatred_no_skull_leaves_roll_unchanged`: CLIENT_USE_HATRED draws one die and puts it in
    /// place of the first Skull; nothing is marked (Hatred is of REGULAR usage); without the skill
    /// nothing is drawn.
    #[test]
    fn hatred_re_rolls_the_first_skull() {
        let hate = Action::new(act::USE_HATRED, 0, 0);
        for (dice, at) in [(&[3, 1, 1][..], Some(1usize)), (&[1, 6][..], Some(0)), (&[5, 2][..], None)] {
            let mut c = game();
            skill(&mut c, ATT, SkillId::Hatred);
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, dice.len() as i16).with(BLOCK_ROLL, pack_dice(dice));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &hate, &mut fx), Flow::Continue);
            let new = SeededDice::new(7).block_die();
            assert_eq!(c.dice.calls, 1);
            let mut want = dice.to_vec();
            if let Some(i) = at {
                want[i] = new;
            }
            assert_eq!(e.p[BLOCK_ROLL], pack_dice(&want), "{dice:?}");
            assert_eq!(e.p[DIE_INDEX], at.map_or(0, |i| i as i16 + 1));
            assert_eq!(state(&e), (action::BLOCK, src::HATRED));
            assert_eq!(c.pos.acting.used_skills.has(SkillId::Hatred), reroll::tracked(SkillId::Hatred));
            assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
            assert_eq!(published(&fx)[1], (ParamKey::BlockRoll, pack_dice(&want) as i32));
        }
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[1]));
        assert_eq!(command(&mut c, &mut e, &hate, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (0, pack_dice(&[1])));
        // Another step does not read the command.
        let mut e = Entry::new(StepId::BlockChoice);
        assert_eq!(crate::steps::command(&mut c, &mut e, &hate, &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// `PlayerData::hatred_of` (`evaluateHatredAvailability`'s `hatredPresent`): a keyword of
    /// the defender among the attacker's bits; a keyword that is not held leaves it open when
    /// the attacker hates anything.
    #[test]
    fn hatred_is_present_by_the_defenders_keywords() {
        use crate::state::keyword;
        let mut a = crate::state::PlayerData::EMPTY;
        let mut d = crate::state::PlayerData::EMPTY;
        // "High Elf;Dark Elf" with the custom "dark elf": Elf (11) and the custom (45).
        a.hatred = keyword::UNHELD | 1 << 11 | 1 << keyword::OFFICIAL;
        d.keywords = 1 << 11;
        assert_eq!(a.hatred_of(&d), Some(true));
        d.keywords = 1 << 36;
        assert_eq!(a.hatred_of(&d), Some(false));
        d.keywords = 1 << 36 | keyword::UNHELD;
        assert_eq!(a.hatred_of(&d), None);
        d.keywords = 1 << 11 | keyword::UNHELD;
        assert_eq!(a.hatred_of(&d), Some(true));
        a.hatred = 0;
        d.keywords = 1 << 36 | keyword::UNHELD;
        assert_eq!(a.hatred_of(&d), Some(false));
    }

    /// engine: step_block_roll.rs::brawler_finds_both_down_die_and_rerolls_it,
    /// `brawler_finds_first_both_down_when_multiple`,
    /// `brawler_no_both_down_leaves_die_index_unchanged`, `bb2025_brawler_rerolls_the_both_down_and_
    /// reports_it`, `a_gui_brawler_re_roll_rerolls_the_both_down_only` (without the reports): the Brawler re-roll draws one die and
    /// puts it in place of the first Both Down; Brawler is marked used (tracked or not, in the
    /// activation's set); a used tracked Brawler draws nothing and keeps the dice.
    #[test]
    fn brawler_re_rolls_the_first_both_down() {
        let brawl = Action::new(act::USE_BRAWLER, 0, 0);
        for (dice, at) in [(&[3, 2, 2][..], Some(1usize)), (&[2, 6][..], Some(0)), (&[5, 1][..], None)] {
            let mut c = game();
            skill(&mut c, ATT, SkillId::Brawler);
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, dice.len() as i16).with(BLOCK_ROLL, pack_dice(dice));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &brawl, &mut fx), Flow::Continue);
            let new = SeededDice::new(7).block_die();
            assert_eq!(c.dice.calls, 1);
            let mut want = dice.to_vec();
            if let Some(i) = at {
                want[i] = new;
            }
            assert_eq!(e.p[BLOCK_ROLL], pack_dice(&want), "{dice:?}");
            assert_eq!(e.p[DIE_INDEX], at.map_or(0, |i| i as i16 + 1));
            assert_eq!(state(&e), (action::BLOCK, src::BRAWLER));
            assert!(c.pos.acting.used_skills.has(SkillId::Brawler));
            assert_eq!(c.pos.used[ATT as usize].has(SkillId::Brawler), reroll::tracked(SkillId::Brawler));
            // The die choice then publishes the new dice.
            assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
            assert_eq!(published(&fx)[1], (ParamKey::BlockRoll, pack_dice(&want) as i32));
        }
        if reroll::tracked(SkillId::Brawler) {
            let mut c = game();
            skill(&mut c, ATT, SkillId::Brawler);
            c.pos.used[ATT as usize].insert(SkillId::Brawler);
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, pack_dice(&[2, 3]));
            assert_eq!(command(&mut c, &mut e, &brawl, &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!((c.dice.calls, e.p[BLOCK_ROLL], e.p[DIE_INDEX]), (0, pack_dice(&[2, 3]), 0));
        }
        // Without the skill nothing is drawn either.
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[2]));
        assert_eq!(command(&mut c, &mut e, &brawl, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (0, pack_dice(&[2])));
    }

    /// step_block_roll.rs, the Brawler arm of the re-roll: with `allowBrawlerOnBothBlocks` on
    /// `mark_skill_used(BRAWLER)` is skipped; the re-roll itself (`use_reroll`, which marks a
    /// tracked skill only) still draws the die.
    #[test]
    fn allow_brawler_on_both_blocks_leaves_brawler_unmarked() {
        let mut c = game();
        c.pos.g.options |= opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS;
        skill(&mut c, ATT, SkillId::Brawler);
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, pack_dice(&[2, 6]));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_BRAWLER, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(c.dice.calls, 1);
        let tracked = reroll::tracked(SkillId::Brawler);
        assert_eq!(c.pos.acting.used_skills.has(SkillId::Brawler), tracked);
        assert_eq!(c.pos.used[ATT as usize].has(SkillId::Brawler), tracked);
    }

    /// engine: step_block_roll.rs::pro_rerolls_single_die_at_die_index,
    /// `pro_block_reroll_rolls_for_pro_and_marks_it_used`, and util_server_re_roll.rs
    /// (`use_pro_re_roll`): the Pro roll (3+) sets the used-Pro bit; when it works one block die
    /// replaces the die at the index; when it fails the dice stay; a used Pro draws nothing.
    #[test]
    fn pro_re_rolls_the_die_at_the_index() {
        for seed in 0..40u64 {
            let mut c = game();
            c.dice = SeededDice::new(seed);
            skill(&mut c, ATT, SkillId::Pro);
            let dice = [1, 4];
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, pack_dice(&dice));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_PRO_BLOCK, 0, 0), &mut fx), Flow::Continue);
            let mut twin = SeededDice::new(seed);
            let pro = twin.d6(crate::dice::RollKind::Other);
            assert!(c.pos.board.state(ATT).unwrap().has_used_pro());
            assert_eq!((e.p[DIE_INDEX], state(&e)), (1, (action::BLOCK, src::PRO)));
            if reroll::skill_roll_successful(pro, 3) {
                assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (2, pack_dice(&[twin.block_die(), 4])));
                assert!(c.pos.acting.used_skills.has(SkillId::Pro));
            } else {
                assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (1, pack_dice(&dice)));
            }
        }
        // Pro used this activation: no roll, the dice stay.
        let mut c = game();
        skill(&mut c, ATT, SkillId::Pro);
        c.pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE | crate::pstate::BIT_USED_PRO));
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[1]));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_PRO_BLOCK, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (0, pack_dice(&[1])));
        // The commands are read by this step only.
        let mut e = Entry::new(StepId::BlockChoice);
        assert_eq!(crate::steps::command(&mut c, &mut e, &Action::new(act::USE_BRAWLER, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
        assert_eq!(SOURCE_NAMES[src::PRO as usize - 1], "Pro");
        assert_eq!(SOURCE_NAMES[src::TEAM as usize - 1], reroll::SOURCE_NAMES[0]);
    }

    /// engine: step_block_roll.rs::pro_rerolls_single_die_at_die_index (the same arm for the
    /// single-die skills: `UnstoppableMomentum | LordOfChaos | WorkingInTandem | WoodlandFury`):
    /// `CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL` keeps the named source and the die index; the skill
    /// re-roll works for a player with the skill (a tracked one unused), one die replaces the die
    /// at the index and the skill is marked used; without the skill, or with a tracked one used,
    /// nothing is drawn and the dice stay.
    #[test]
    fn a_single_die_skill_re_rolls_the_die_at_the_index() {
        for s in [src::LORD_OF_CHAOS, src::UNSTOPPABLE_MOMENTUM, src::WOODLAND_FURY, src::WORKING_IN_TANDEM] {
            let sk = skill_of_source(s).unwrap();
            let mut c = game();
            skill(&mut c, ATT, sk);
            let skill = sk;
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 3).with(BLOCK_ROLL, pack_dice(&[1, 2, 3]));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SINGLE_BLOCK_DIE, 1, s), &mut fx), Flow::Continue);
            let new = SeededDice::new(7).block_die();
            assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (1, pack_dice(&[1, new, 3])), "{skill:?}");
            assert_eq!((e.p[DIE_INDEX], state(&e)), (2, (action::BLOCK, s)));
            assert!(c.pos.acting.used_skills.has(skill));
            assert_eq!(c.pos.used[ATT as usize].has(skill), reroll::tracked(skill));
            assert_eq!(SOURCE_NAMES[s as usize - 1].replace(' ', "").to_lowercase(), format!("{skill:?}").to_lowercase());
            // The die choice then publishes the new dice.
            assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 1, 0), &mut fx), Flow::Next);
            assert_eq!(published(&fx)[1], (ParamKey::BlockRoll, pack_dice(&[1, new, 3]) as i32));
            // Used up (tracked): the next re-roll draws nothing.
            if reroll::tracked(skill) {
                let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, pack_dice(&[1, 1]));
                assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SINGLE_BLOCK_DIE, 0, s), &mut fx), Flow::Continue);
                assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (1, pack_dice(&[1, 1])));
            }
            // Without the skill: the source is kept, nothing drawn.
            let mut c = game();
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, pack_dice(&[1, 2]));
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SINGLE_BLOCK_DIE, 0, s), &mut fx), Flow::Continue);
            assert_eq!((c.dice.calls, e.p[BLOCK_ROLL], state(&e)), (0, pack_dice(&[1, 2]), (action::BLOCK, s)));
        }
        // A source that is no single-die skill, and a negative index, are not this command's.
        let mut c = game();
        for (a, b) in [(0, src::PRO), (0, src::SAVAGE_BLOW), (-1, src::LORD_OF_CHAOS)] {
            let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[1]));
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SINGLE_BLOCK_DIE, a, b), &mut Box::new(Fx::new())), Flow::Unported);
        }
    }

    /// The live path's answer for an attacker with the one skill `id` (used up or not),
    /// declaring `action`, on the dice `dice` after a fresh roll, no team re-roll in the bank:
    /// whether the skill half has options ([`skill_half`]) and the prompt the step's wait shows
    /// ([`wait_half`]). `defender`: a negative count, the defender choosing.
    fn single_die_offer_by(id: SkillId, used: bool, action: PlayerAction, dice: &[i32], defender: bool) -> (bool, Half) {
        let mut c = game();
        c.pos.acting.action = Some(action);
        skill(&mut c, ATT, id);
        if used {
            c.pos.acting.used_skills.insert(id);
        }
        let n = dice.len() as i16;
        let e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, if defender { -n } else { n }).with(BLOCK_ROLL, pack_dice(dice));
        (skill_half(&c.pos, &e).unwrap(), wait_half(&c.pos, &e).unwrap())
    }

    /// [`single_die_offer_by`] with the attacker choosing; `true` when the skill half is offered
    /// (both answers agree).
    fn single_die_offer(id: SkillId, used: bool, action: PlayerAction, dice: &[i32]) -> bool {
        let (skill, half) = single_die_offer_by(id, used, action, dice, false);
        assert_eq!(half == Half::Skill, skill, "{id:?} {dice:?}");
        skill
    }

    /// (m37 ledger) Lord of Chaos (Lord Borak; once a game, `canRerollSingleBlockDieOncePerPeriod`,
    /// source LORD_OF_CHAOS): offered on any block die (a push, a skull, a blitz too) while
    /// unused; used, nothing (no team re-roll).
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/special/LordOfChaos.java
    #[test]
    fn lord_of_chaos_re_rolls_a_block_die_once() {
        for (action, dice) in [(PlayerAction::Block, &[3][..]), (PlayerAction::Block, &[1]), (PlayerAction::Blitz, &[6, 3])] {
            assert!(single_die_offer(SkillId::LordOfChaos, false, action, dice), "{action:?} {dice:?}");
            assert!(!single_die_offer(SkillId::LordOfChaos, true, action, dice), "{action:?} {dice:?}");
        }
        assert_eq!(skill_of_source(src::LORD_OF_CHAOS), Some(SkillId::LordOfChaos));
    }

    /// (m37 ledger) Unstoppable Momentum (H'thark; `canRerollSingleBlockDieDuringBlitz`, source
    /// UNSTOPPABLE_MOMENTUM): offered on the dice of a blitz only, whatever they show; never on a
    /// plain block; used this activation, nothing.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/special/UnstoppableMomentum.java
    #[test]
    fn unstoppable_momentum_re_rolls_a_block_die_during_a_blitz() {
        for dice in [&[3][..], &[1], &[6, 5]] {
            assert!(single_die_offer(SkillId::UnstoppableMomentum, false, PlayerAction::Blitz, dice), "{dice:?}");
            assert!(!single_die_offer(SkillId::UnstoppableMomentum, false, PlayerAction::Block, dice), "{dice:?}");
            assert!(!single_die_offer(SkillId::UnstoppableMomentum, true, PlayerAction::Blitz, dice), "{dice:?}");
        }
        assert_eq!(skill_of_source(src::UNSTOPPABLE_MOMENTUM), Some(SkillId::UnstoppableMomentum));
    }

    /// (m37 ledger) Woodland Fury (Willow; once a game,
    /// `canRerollSingleBlockDieWhenWouldBeKnockedDown`, source WOODLAND_FURY): the single-die
    /// source is offered (the skill half, at the step's wait) when `blockWouldKnockDownAttacker`
    /// holds: a Skull or a Both Down without Block knocks the attacker down; with the attacker
    /// choosing all the dice must, with the defender choosing any one. Not on a push or a POW
    /// alone; used, never.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/special/WoodlandFury.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/block/StepBlockRoll.java:305
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/util/UtilPlayer.java:713 (blockWouldKnockDownAttacker)
    #[test]
    fn woodland_fury_re_rolls_a_block_die_that_would_knock_her_down() {
        let wf = SkillId::WoodlandFury;
        let block = PlayerAction::Block;
        // (dice, attacker choosing, defender choosing)
        for (dice, own, against) in [
            (&[1][..], true, true),
            (&[2], true, true),
            (&[1, 2], true, true),
            (&[3], false, false),
            (&[6], false, false),
            (&[1, 6], false, true),
            (&[2, 4], false, true),
            (&[5, 6, 3], false, false),
        ] {
            for (defender, offered) in [(false, own), (true, against)] {
                let want = (offered, if offered { Half::Skill } else { Half::Die });
                assert_eq!(single_die_offer_by(wf, false, block, dice, defender), want, "{dice:?} defender {defender}");
                assert_eq!(single_die_offer_by(wf, true, block, dice, defender), (false, Half::Die), "{dice:?} defender {defender}");
            }
        }
        // Block makes a Both Down safe: only the Skull knocks her down.
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(wf);
        skills.insert(SkillId::Block);
        c.pos.players[ATT as usize].set_skills(skills);
        let e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[2]));
        assert_eq!(skill_half(&c.pos, &e), Some(false));
        let e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[1]));
        assert_eq!(skill_half(&c.pos, &e), Some(true));
        assert_eq!(skill_of_source(src::WOODLAND_FURY), Some(wf));
    }

    /// engine: step_block_roll.rs::savage_blow_rerolls_selected_dice_positions,
    /// `savage_blow_empty_dice_indexes_does_fresh_roll`: one die for each index, in order, put
    /// at the index (the others kept), Savage Blow marked used; no index: all the dice afresh.
    /// Without the skill the command is not decided; a later pass with the source and without
    /// the indexes only when the tracked skill is used up.
    #[test]
    fn savage_blow_re_rolls_the_chosen_dice() {
        let (n, b) = pack_indexes(&[0, 2]).unwrap();
        assert_eq!((n, b), (2, 2 << 3));
        assert_eq!(pack_indexes(&[0, 8]), None);
        assert_eq!(pack_indexes(&[0, 1, 2, 3, 4, 5]), None);
        assert_eq!(pack_indexes(&[]), Some((0, 0)));
        let mut c = game();
        skill(&mut c, ATT, SkillId::SavageBlow);
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 3).with(BLOCK_ROLL, pack_dice(&[1, 2, 3]));
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_MULTI_BLOCK_DICE, n, b), &mut fx), Flow::Continue);
        let mut twin = SeededDice::new(7);
        let new = [twin.block_die(), twin.block_die()];
        assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (2, pack_dice(&[new[0], 2, new[1]])));
        assert_eq!(state(&e), (action::BLOCK, src::SAVAGE_BLOW));
        assert!(c.pos.acting.used_skills.has(SkillId::SavageBlow));
        assert_eq!(SOURCE_NAMES[src::SAVAGE_BLOW as usize - 1], "Savage Blow");
        // A later pass with the source (never run in play, m37 class a): with the tracked skill
        // used up the re-roll fails and the dice stay.
        if reroll::tracked(SkillId::SavageBlow) {
            let mut again = e;
            let flow = start(&mut c, &mut again, &mut fx);
            assert_eq!((flow, again.p[BLOCK_ROLL], c.dice.calls), (Flow::Continue, e.p[BLOCK_ROLL], 2));
        }
        // No index: all the dice afresh.
        let mut c = game();
        skill(&mut c, ATT, SkillId::SavageBlow);
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, -2).with(BLOCK_ROLL, pack_dice(&[1, 1]));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_MULTI_BLOCK_DICE, 0, 0), &mut fx), Flow::Continue);
        let mut twin = SeededDice::new(7);
        assert_eq!((c.dice.calls, e.p[BLOCK_ROLL]), (2, pack_dice(&[twin.block_die(), twin.block_die()])));
        // Without Savage Blow: not decided, nothing changed.
        let mut c = game();
        let mut e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 1).with(BLOCK_ROLL, pack_dice(&[1]));
        let before = e;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_MULTI_BLOCK_DICE, 1, 0), &mut fx), Flow::Unported);
        assert_eq!((e, c.dice.calls), (before, 0));
        // Only StepBlockRoll reads the two commands.
        let mut e = Entry::new(StepId::BlockChoice);
        for kind in [act::USE_SINGLE_BLOCK_DIE, act::USE_MULTI_BLOCK_DICE] {
            assert_eq!(crate::steps::command(&mut c, &mut e, &Action::new(kind, 0, src::LORD_OF_CHAOS), &mut fx), Flow::Unported);
        }
    }

    /// The four source bits (6 to 9 of STATE) hold every source and leave the other fields of
    /// the word alone; the loader's field is the same four bits.
    #[test]
    fn the_source_takes_four_bits() {
        for s in 0..=src::HATRED {
            let mut w = SUCCESSFUL_DAUNTLESS | (action::BLOCK << RR_SHIFT) | (1 << 10);
            set_source(&mut w, s);
            assert_eq!((source(w), reroll::action_of(w, RR_SHIFT), w & 1, w >> 10), (s, action::BLOCK, 1, 1));
        }
        let f = FIELDS.iter().find(|f| f.json == "reRollSource").unwrap();
        assert_eq!((f.shift, f.bits, f.bias), (SOURCE_SHIFT, 4, 1));
        assert_eq!(SOURCE_NAMES.len(), src::HATRED as usize);
    }

    /// `handle_initial_roll_and_reroll_with_explicit_selection` with the selection state's
    /// `canAddBlockDie` skill (no engine test of its own; the engine's comment at :884-895):
    /// one more die on a block of one or two dice, the skill then marked used; none on three
    /// dice or dice against.
    #[test]
    fn the_target_selections_skill_adds_a_block_die() {
        use crate::state::{ts, TargetSel};
        let gored = || {
            let mut used = SkillSet::EMPTY;
            used.insert(SkillId::GoredByTheBull);
            TargetSel { status: ts::SELECTED, selected: DEF, used_skills: used, ..TargetSel::NEW }
        };
        assert!(crate::props::skill_props(SkillId::GoredByTheBull).has(prop::CAN_ADD_BLOCK_DIE));
        for (st, want, marked) in [(3, 2i16, true), (4, 3, true), (7, 3, false), (2, -2, false)] {
            let mut c = game();
            c.pos.acting.action = Some(PlayerAction::Blitz);
            c.pos.players[ATT as usize].stats[stat::ST] = st;
            c.pos.target = Some(gored());
            let mut e = Entry::new(StepId::BlockRoll);
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue, "ST {st}");
            assert_eq!((e.p[NR_OF_DICE], c.dice.calls), (want, want.unsigned_abs() as u64), "ST {st}");
            assert_eq!(c.pos.acting.used_skills.has(SkillId::GoredByTheBull), marked, "ST {st}");
        }
        // A used skill without the property adds nothing.
        let mut c = game();
        let mut used = SkillSet::EMPTY;
        used.insert(SkillId::Block);
        c.pos.target = Some(TargetSel { status: ts::SELECTED, selected: DEF, used_skills: used, ..TargetSel::NEW });
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.p[NR_OF_DICE], 1);
        assert_eq!(add_block_die_skill(&used), None);
    }

    /// (m37 r6) The skills with `canAddBlockDie`: one skill (and its edition twins, never both
    /// on one player), so a target selection never holds two (`add_block_die_skill`'s
    /// assertion).
    #[test]
    fn the_skills_that_add_a_block_die_are_one_skill() {
        let with: Vec<SkillId> = SkillId::ALL.iter().copied().filter(|s| crate::props::skill_props(*s).has(prop::CAN_ADD_BLOCK_DIE)).collect();
        assert_eq!(with, vec![SkillId::GoredByTheBull], "{with:?}");
    }

    /// Dice against the attacker: three dice for half the strength, the count negative.
    #[test]
    fn dice_against_are_rolled_too() {
        let mut c = game();
        c.pos.players[DEF as usize].stats[stat::ST] = 7;
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[NR_OF_DICE], c.dice.calls), (-3, 3));
        assert!(packed_die(e.p[BLOCK_ROLL], 2) != 0 && packed_die(e.p[BLOCK_ROLL], 3) == 0);
    }

    /// A block on a team-mate (an Animal Savagery lash-out, a Blood Lust bite; vampire v
    /// wood_elf seed 60227 of the engine self-play) counts the assists as server_util_player.rs
    /// `find_block_strength_core` does: the defender's team, the attacker's own, marks both
    /// sides' helpers (an unmarked team-mate next to the defender assists, one next to another
    /// team-mate does not); when one of the two ignores block assists (the goblin bb2025
    /// Fanatic case) neither side counts any.
    #[test]
    fn a_block_on_a_team_mate_counts_the_team_as_the_defenders() {
        let mut c = game();
        place(&mut c, MATE, 6, 6);
        c.pos.g.defender = MATE;
        assert_eq!(dice(&c), 1);
        place(&mut c, 3, 7, 6);
        assert_eq!(dice(&c), 2);
        place(&mut c, 4, 8, 6);
        assert_eq!(dice(&c), 1);
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!((e.p[NR_OF_DICE], c.dice.calls), (1, 1));
        let mut c = game();
        place(&mut c, MATE, 6, 6);
        c.pos.g.defender = MATE;
        let mut e = Entry::new(StepId::BlockRoll);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BallAndChain);
        c.pos.players[ATT as usize].set_skills(skills);
        assert!(c.pos.players[ATT as usize].has_prop(prop::IGNORE_BLOCK_ASSISTS));
        let st = c.pos.players[ATT as usize].stats[stat::ST] as i32;
        assert_eq!(block_strength(&c.pos, ATT, st, MATE), st);
        assert_eq!(block_strength(&c.pos, MATE, 3, ATT), 3);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert!(e.p[NR_OF_DICE] != 0);
    }

    /// `set_parameter_successful_dauntless`, `set_parameter_double_target_strength`: stored and
    /// consumed; anything else passes.
    #[test]
    fn the_two_parameters_are_consumed() {
        let mut e = Entry::new(StepId::BlockRoll);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::SuccessfulDauntless, v: 1 }), Recv::Consumed);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DoubleTargetStrength, v: 1 }), Recv::Consumed);
        assert_eq!((e.p[STATE], e.phase), (SUCCESSFUL_DAUNTLESS, PH_DOUBLE_TARGET_STRENGTH));
        reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::BLOCK);
        set_param(&mut e, &Param { key: ParamKey::SuccessfulDauntless, v: 0 });
        assert_eq!(e.p[STATE], action::BLOCK << RR_SHIFT);
        for key in [ParamKey::NrOfDice, ParamKey::OldDefenderState, ParamKey::UsingStab, ParamKey::EndTurn] {
            let before = e;
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(e, before);
        }
        assert_eq!(RESULT_NAMES[result::POW_PUSHBACK as usize + 1], "POW/PUSH");
    }
}
