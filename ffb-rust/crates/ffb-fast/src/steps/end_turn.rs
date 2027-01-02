//! bb2025 `StepEndTurn`: `ffb-engine/src/step/bb2025/step_end_turn.rs`.
//!
//! # Everything the engine step does, in its order (`execute_step`)
//!
//! 1. Hide the dialog, drop the step's prompt (no state).
//! 2. First pass only (`turn_nr == 0`): keep the playing team's turn number, the half and
//!    `is_home_turn_ending = home_playing` in the step.
//! 3. Only while not within the secret-weapon handling:
//!    1. Turn mode BLITZ, KICKOFF_RETURN, PASS_BLOCK, ILLEGAL_SUBSTITUTION, SWARMING or
//!       DUMP_OFF_PASS_BLOCK: publish END_TURN(true), next step. Nothing else.
//!    2. `touchdown` (once): ball in play, not moving, its carrier not prone or stunned, in the
//!       end zone the carrier attacks.
//!    3. `use_star_of_the_show` (once): on a touchdown by a player with an unused
//!       canGrantReRollAfterTouchdown skill a skill-use prompt (the step waits); else false.
//!    4. `mark_played_and_secret_weapons` (REGULAR or KICKOFF): every player on the pitch (a
//!       state that can be set up next drive, not RESERVE) with getsSentOffAtEndOfDrive gets
//!       `has_used_secret_weapon`; in REGULAR the playing team's such players count a turn played.
//!    5. `end_game = false`; `new_half` = both teams' turn number >= 8.
//!    6. Once (`next_sequence_pushed`):
//!       1. REGULAR / BLITZ: `stalling = false`; with the playing team's turn number >= 1 its
//!          additional assists = 0; the playing team's `cheering_fans_block_assist` = what is left.
//!       2. `active_shadowers` cleared.
//!       3. Touchdown: the scorer's touchdown count and the team's score + 1, `home_playing` =
//!          the scorer's team, off-turn: that team's turn number + 1 and `new_half` again; turn
//!          mode SETUP, `setup_offense = false`.
//!          No touchdown, KICKOFF: `home_playing` flipped, the new team's turn number + 1,
//!          `turn_started = false`, `first_turn_after_kickoff = true`, turn mode REGULAR.
//!          No touchdown, REGULAR: a new half → turn mode SETUP, `setup_offense = false`;
//!          else `home_playing` flipped and the new team's turn number + 1. Then (both)
//!          `turn_started = false`, `first_turn_after_kickoff = false` of the team now playing.
//!       4. `refresh_players_for_turn_start`: every player's ONCE_PER_TURN and
//!          ONCE_PER_TURN_BY_TEAM_MATE skills unused, the Wisdom of the White Dwarf grant
//!          removed; then per player with a state, home team first: BLOCKED / MOVING / FALLING /
//!          HIT_ON_GROUND → STANDING, STANDING / PRONE keep the base, both with active =
//!          (away player while home plays) or not hasToMissTurn; STUNNED of the team now playing
//!          → PRONE, not active; the used-Pro bit cleared for all; a player not set active
//!          loses the Baleful Hex enhancement.
//!       5. Move squares, track numbers, dice decorations cleared.
//!       6. Touchdown without a new half: ball off the pitch, not in play, ONCE_PER_DRIVE
//!          skills unused.
//!       7. The next sequence (`push_next_sequence`): new half → Kickoff (half 1; half 2 drawn
//!          with overtime, with coin choice) or `end_game`; touchdown → EndGame (golden goal)
//!          or Kickoff; turn mode not REGULAR → Kickoff; else Inducement(START_OF_OWN_TURN,
//!          `home_playing`). Kickoff also sets `remove_used_secret_weapons`. Sounds.
//!       8. Turn timer stopped, turn time 0 (server).
//! 4. New half or touchdown, once: `report_secret_weapons_used`: 2d6 per used secret weapon
//!    with a penalty value, home team first; the flag stays when total >= penalty.
//! 5. The gates (asked at a drive end that is not the end of the game): argue the call away,
//!    Bribery and Corruption re-roll of natural ones, argue the call home, re-roll again,
//!    bribes away, bribes home. Each is a prompt the step waits on; the answers roll a d6 per
//!    player argued or bribed for.
//! 6. With all four choices made:
//!    1. `remove_used_secret_weapons` (when asked): flagged players BANNED and boxed.
//!    2. `restore_weather` only before WEATHER_MAGE_STAYS (off the newest revision).
//!    3. `recover_knockouts_and_fainting` (once). New half or touchdown: zapped players
//!       restored; per KO player a d6 (+ keg, + Bugman's) → RESERVE and boxed; EXHAUSTED /
//!       SETUP_PREVENTED → RESERVE; in sweltering heat a d3 and that many random players per
//!       team EXHAUSTED and boxed; all players into the box. Always: the turn-end report.
//!    4. Cards and prayers UNTIL_END_OF_TURN and UNTIL_END_OF_OPPONENTS_TURN deactivated; at a
//!       drive end also UNTIL_END_OF_DRIVE and the cards UNTIL_END_OF_HALF, Dodgy Snack
//!       removed, the one-drive re-rolls taken back, `prepare_for_setup`; at a new half the
//!       leader state (half 1) and the prayers UNTIL_END_OF_HALF.
//!    5. Star of the Show re-roll (drive end, accepted), before or after the new half starts.
//!    6. `Game::start_turn`: pass coordinate, bomb pass state, acting player, thrower,
//!       defender, last defender cleared; both teams' per-turn flags and acted players
//!       cleared; `timeout_enforced = false`, `concession_possible = true`.
//!    7. Next step, with the sequence of 3.6.7. A new half that is not the last: `start_half`.
//!       `end_game`: the EndGame sequence. Turn timer, FUMBBL update (server).
//!
//! # Ported
//!
//! A fresh step (never waited) that ends a turn in turn mode REGULAR or hands over in turn mode
//! KICKOFF: 2, 3.1, 3.2, 3.4 (the secret weapon mark), 3.5, 3.6.1 to 3.6.5, 3.6.7 (the
//! Inducement sequence), 6.6 and 6.7, in that order.
//!
//! The end of a drive, by a touchdown or by the end of a half: also 3.6.3 (the score, the
//! scorer's team plays, SETUP mode), 3.6.6, 3.6.7 (the Kickoff sequence, `seqs::kickoff`, with
//! the coin toss at a half-2 draw with overtime; the EndGame sequence at the end of the game
//! and at a golden goal), 6.3 (knock-out recovery, sweltering heat, everybody into the box),
//! 6.4 (the one-drive re-rolls, `prepare_for_setup`, the leader state at half time) and 6.7
//! (`start_half`, half 3 too). The gates are asked by the engine's `is_end_of_game`.
//!
//! The secret weapons at a drive end (4, 5, 6.1): the 2d6 against the penalty value of each
//! used weapon that has one, at every drive end; at a drive end that is not the end of the
//! game the four gates in the engine's order (argue the call away, home, bribes away, home),
//! each a wait the step is entered at and re-entered from (`command`): the argue roll per
//! player named (a 6 keeps the weapon, with Friends with the Ref and a Biased Referee; a
//! natural 1 bans the coach unless a Bribery and Corruption re-roll is left, which is used
//! unasked, as bb2025 always does), the bribe roll per player named (a 1 fails, with
//! ONLY_ONE_BRIBE_PER_SEND_OFF the player is not offered again), the I'll be back! skill spent
//! in place of the first send-off; then the weapons still marked are BANNED and boxed.
//!
//! Unported, where it is met (see `start`, `command`, `drive_end_unzap_is_held` and
//! `drive_end_is_fielded`, the latter class c: not fielded in bb2025): a zapped player at a drive end whose original the table does not
//! hold (`unzap_is_held`; the held ones are put back by `unzap_players`, 12-26; m37 lane T r16:
//! impossible past the entry gate, asserted); an end of the game in a
//! conceded game or in admin mode; an argued player or a failed bribe in team slot 17 or up
//! (a team of more than 17 players; a bb2025 team has at most 16), or a player of the other
//! team named in an answer; the argue roll while `Scalars::argue_unheld`;
//! the bribe question while `TurnData::bribes_used` is -1; a command that is not the answer to
//! the open gate; a captured turn number above 63.
//!
//! Payload (all of it loaded from the engine step's JSON and compared):
//! - [`W0`]: the half (two bits) and the turn number (six bits) the engine step keeps from its
//!   first pass, and the scorer (slot + 1, seven bits).
//! - [`W1`]: `nextSequencePushed`, `removeUsedSecretWeapons`, `newHalf`, `endGame`,
//!   `withinSecretWeaponHandling`, and the values of the six optional booleans; whether each of
//!   those six holds a value is its bit of `Entry::phase` (`PH_*`).
//! - `playerIdsArgued` and `playerIdsFailedBribe` (sets: the engine keeps `HashSet`s and asks
//!   only whether they hold a player): a bit a team slot, team slots 0 to 16 of each team, in
//!   one 70-bit field over words 2 to 5 and the top bits of [`W1`] and [`W0`] ([`sets_of`],
//!   [`argued_of`], [`failed_of`]). The failed set can hold players of both teams: the engine
//!   empties it when a team's bribe question closes with an answer, not when it closes because
//!   the team has no bribe left. (Payload change of 12-27: the two sets were three players a
//!   team each, a word a team and set.)
//! - (m37 r9) `isHomeTurnEnding`, which the engine keeps outside its JSON: `Entry::phase` bits
//!   [`PH_ENDING_SET`] and [`PH_ENDING_HOME`] (loaded from the step's unsaved fields and
//!   compared), so an accepted Star of the Show at a drive end whose secret-weapon gates wait is
//!   granted at the last pass to the team whose turn ended.
//! Not held: `playerIdsNaturalOnes` (always empty on the newest revision: a natural 1 bans the
//! coach, so it is re-rolled at once or not at all).

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::state::{ind, opt};
use crate::geom::FIELD_WIDTH;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, skill_props, SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN, SKILLS_USABLE_EVERY_TURN, SKILLS_USAGE_REGULAR};
use crate::pstate::{BANNED, BLOCKED, FALLING, HIT_ON_GROUND, MOVING, PRONE, RESERVE, STANDING, STUNNED};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{td, Acting, Position, SkillSet, TurnData};
use crate::steps::{Field, FieldKind};
use crate::geom::Coord;

/// Half (bits 0 and 1), turn number (bits 2 to 7), scorer + 1 (bits 8 to 14).
pub const W0: usize = 0;
/// The `B_*` bits.
pub const W1: usize = 1;
/// The two player sets, `playerIdsArgued` and `playerIdsFailedBribe`, share one 70-bit field
/// ([`sets_of`]): words 2 to 5 (bits 0 to 63), the top five bits of [`W1`] from
/// [`W1_SETS_SHIFT`] (64 to 68) and the top bit of [`W0`] (69). Each set is a bit a team slot
/// of each team, [`TEAM_BITS`] a team: the argued players home at bit 0, away at 17; the
/// failed bribes home at [`FAILED_SHIFT`], away 17 above. (A bb2025 team has at most 16
/// players; the engine keeps both sets as `HashSet`s and only asks whether they hold a player.)
pub const ARGUED: usize = 2;
/// The second word of the sets (the field list names the first two).
pub const FAILED: usize = 3;
/// The team slots a set holds of each team in the entry (slot 17 and up: in the continuation
/// entry, [`CONT_SETS`]).
pub const TEAM_BITS: u32 = 17;
/// Where the failed bribes start in the field.
pub const FAILED_SHIFT: u32 = 2 * TEAM_BITS;
/// The five bits of the sets in [`W1`] (above `B_STAR`).
pub const W1_SETS_SHIFT: u8 = 11;
/// The bit of the sets in [`W0`] (above the scorer).
pub const W0_SETS_SHIFT: u8 = 15;

const HALF_BITS: u8 = 2;
const TURN_SHIFT: u8 = 2;
const TURN_BITS: u8 = 6;
const SCORER_SHIFT: u8 = 8;
const SCORER_BITS: u8 = 7;

pub const B_NEXT_SEQUENCE_PUSHED: u8 = 0;
pub const B_REMOVE_USED_SECRET_WEAPONS: u8 = 1;
pub const B_NEW_HALF: u8 = 2;
pub const B_END_GAME: u8 = 3;
pub const B_WITHIN: u8 = 4;
pub const B_TOUCHDOWN: u8 = 5;
pub const B_ARGUE_HOME: u8 = 6;
pub const B_ARGUE_AWAY: u8 = 7;
pub const B_BRIBES_HOME: u8 = 8;
pub const B_BRIBES_AWAY: u8 = 9;
pub const B_STAR: u8 = 10;

/// `Entry::phase`: the optional boolean holds a value.
pub const PH_TOUCHDOWN: u8 = 1 << 0;
pub const PH_ARGUE_HOME: u8 = 1 << 1;
pub const PH_ARGUE_AWAY: u8 = 1 << 2;
pub const PH_BRIBES_HOME: u8 = 1 << 3;
pub const PH_BRIBES_AWAY: u8 = 1 << 4;
pub const PH_STAR: u8 = 1 << 5;
/// The `Entry::phase` bits the engine step's JSON carries (the bridge compares them).
pub const PH_LOADED: u8 = PH_TOUCHDOWN | PH_ARGUE_HOME | PH_ARGUE_AWAY | PH_BRIBES_HOME | PH_BRIBES_AWAY | PH_STAR;
/// (m37 r9) `isHomeTurnEnding`, which the engine holds outside its JSON (the bridge loads it
/// from the step's unsaved fields and compares it): set, and its value (the home team's turn
/// ends). Captured with the turn number (`execute_step` while `turnNr` is 0).
pub const PH_ENDING_SET: u8 = 1 << 6;
pub const PH_ENDING_HOME: u8 = 1 << 7;

/// The held `isHomeTurnEnding`.
#[inline]
pub const fn ending_home(e: &Entry) -> Option<bool> {
    if e.phase & PH_ENDING_SET != 0 {
        Some(e.phase & PH_ENDING_HOME != 0)
    } else {
        None
    }
}

fn set_ending_home(e: &mut Entry, home: bool) {
    e.phase = (e.phase & !(PH_ENDING_SET | PH_ENDING_HOME)) | PH_ENDING_SET | if home { PH_ENDING_HOME } else { 0 };
}

/// The 70-bit field of the two player sets (see [`ARGUED`]).
pub const fn sets_of(e: &Entry) -> u128 {
    e.p[2] as u16 as u128
        | (e.p[3] as u16 as u128) << 16
        | (e.p[4] as u16 as u128) << 32
        | (e.p[5] as u16 as u128) << 48
        | ((e.p[W1] as u16 >> W1_SETS_SHIFT) as u128 & 0x1f) << 64
        | ((e.p[W0] as u16 >> W0_SETS_SHIFT) as u128 & 1) << 69
}

/// Writes the 70-bit field of the two player sets; the other bits of [`W0`] and [`W1`] stay.
fn put_sets(e: &mut Entry, v: u128) {
    e.p[2] = v as u16 as i16;
    e.p[3] = (v >> 16) as u16 as i16;
    e.p[4] = (v >> 32) as u16 as i16;
    e.p[5] = (v >> 48) as u16 as i16;
    let w1 = e.p[W1] as u16 & !(0x1f << W1_SETS_SHIFT) | ((v >> 64 & 0x1f) as u16) << W1_SETS_SHIFT;
    e.p[W1] = w1 as i16;
    let w0 = e.p[W0] as u16 & !(1 << W0_SETS_SHIFT) | ((v >> 69 & 1) as u16) << W0_SETS_SHIFT;
    e.p[W0] = w0 as i16;
}

const TEAM_MASK: u128 = (1 << TEAM_BITS) - 1;

/// One set of the field, at `shift` (a bit a team slot; home, away).
const fn set_at(e: &Entry, shift: u32) -> [u32; 2] {
    let v = sets_of(e) >> shift;
    [(v & TEAM_MASK) as u32, (v >> TEAM_BITS & TEAM_MASK) as u32]
}

fn put_set_at(e: &mut Entry, shift: u32, set: [u32; 2]) {
    debug_assert!(set_fits(set));
    let bits = (set[0] as u128 | (set[1] as u128) << TEAM_BITS) << shift;
    let v = sets_of(e) & !((TEAM_MASK | TEAM_MASK << TEAM_BITS) << shift) | bits;
    put_sets(e, v);
}

/// Whether the payload holds this player set (none in team slot 17 or up).
pub const fn set_fits(set: [u32; 2]) -> bool {
    set[0] >> TEAM_BITS == 0 && set[1] >> TEAM_BITS == 0
}

/// (m37 r15) `Entry::phase` of the step's continuation entry (`stack::F_CONT`) that holds the
/// sets' players in team slot [`TEAM_BITS`] and up, a word a team and set: word 0 the argued
/// home players, 1 the argued away players, 2 and 3 the failed bribes home and away; bit `i`
/// of a word is team slot 17 + `i` (15 bits). The step has the entry only while a set holds
/// such a player ([`store_with`]).
pub const CONT_SETS: u8 = 1;

/// (m37 r15) The sets' players past team slot 16 the continuation entries among `conts` hold
/// (argued, failed; home, away; bit 0 = team slot 17).
pub fn high_of(conts: &[Entry]) -> [[u32; 2]; 2] {
    let mut h = [[0u32; 2]; 2];
    for c in conts {
        if c.step == crate::enums::StepId::EndTurn && c.phase == CONT_SETS {
            h = [[c.p[0] as u16 as u32, c.p[1] as u16 as u32], [c.p[2] as u16 as u32, c.p[3] as u16 as u32]];
        }
    }
    h
}

/// (m37 r15) The continuation entry of the high set bits `h` ([`high_of`]); `None` when all
/// are 0.
pub fn sets_cont(h: [[u32; 2]; 2]) -> Option<Entry> {
    if h == [[0; 2]; 2] {
        return None;
    }
    let mut c = Entry::new(crate::enums::StepId::EndTurn);
    c.flags = crate::stack::F_CONT;
    c.phase = CONT_SETS;
    c.p[0] = h[0][0] as u16 as i16;
    c.p[1] = h[0][1] as u16 as i16;
    c.p[2] = h[1][0] as u16 as i16;
    c.p[3] = h[1][1] as u16 as i16;
    Some(c)
}

/// (m37 r15) [`state_of`] with the set bits of the continuation entries `conts`.
pub fn state_with(e: &Entry, conts: &[Entry]) -> State {
    let mut s = state_of(e);
    let h = high_of(conts);
    for t in 0..2 {
        s.argued[t] |= h[0][t] << TEAM_BITS;
        s.failed[t] |= h[1][t] << TEAM_BITS;
    }
    s
}

/// (m37 r15) [`store`] of a state whose sets may hold players past team slot 16: those go to
/// the continuation entry, given to the machine through `fx` (none when no set holds one).
/// `false`: a half or turn number the payload cannot hold (nothing written).
pub fn store_with(e: &mut Entry, s: &State, fx: &mut Fx) -> bool {
    let low = (1u32 << TEAM_BITS) - 1;
    let mut lo = *s;
    let mut h = [[0u32; 2]; 2];
    for t in 0..2 {
        lo.argued[t] &= low;
        lo.failed[t] &= low;
        h[0][t] = s.argued[t] >> TEAM_BITS;
        h[1][t] = s.failed[t] >> TEAM_BITS;
    }
    if !store(e, &lo) {
        return false;
    }
    match sets_cont(h) {
        Some(c) => fx.set_conts(&[c]),
        None => fx.set_conts(&[]),
    }
    true
}

/// The argued players of the payload (a bit a team slot; home, away).
pub const fn argued_of(e: &Entry) -> [u32; 2] {
    set_at(e, 0)
}

/// Writes the argued players ([`argued_of`]). They must fit ([`set_fits`]).
pub fn put_argued(e: &mut Entry, argued: [u32; 2]) {
    put_set_at(e, 0, argued);
}

/// The failed bribes of the payload (a bit a team slot; home, away).
pub const fn failed_of(e: &Entry) -> [u32; 2] {
    set_at(e, FAILED_SHIFT)
}

/// Writes the failed bribes ([`failed_of`]). They must fit ([`set_fits`]).
pub fn put_failed(e: &mut Entry, failed: [u32; 2]) {
    put_set_at(e, FAILED_SHIFT, failed);
}

pub const FIELDS: &[Field] = &[
    Field::new("half", W0, FieldKind::Int, 0).packed(0, HALF_BITS),
    Field::new("turnNr", W0, FieldKind::Int, 0).packed(TURN_SHIFT, TURN_BITS),
    Field::new("playerIdTouchdown", W0, FieldKind::Player, 0).plus_one().packed(SCORER_SHIFT, SCORER_BITS),
    Field::bit("nextSequencePushed", W1, B_NEXT_SEQUENCE_PUSHED),
    Field::bit("removeUsedSecretWeapons", W1, B_REMOVE_USED_SECRET_WEAPONS),
    Field::bit("newHalf", W1, B_NEW_HALF),
    Field::bit("endGame", W1, B_END_GAME),
    Field::bit("withinSecretWeaponHandling", W1, B_WITHIN),
    Field::bit("touchdown", W1, B_TOUCHDOWN).written(PH_TOUCHDOWN),
    Field::bit("argueTheCallChoiceHome", W1, B_ARGUE_HOME).written(PH_ARGUE_HOME),
    Field::bit("argueTheCallChoiceAway", W1, B_ARGUE_AWAY).written(PH_ARGUE_AWAY),
    Field::bit("bribesChoiceHome", W1, B_BRIBES_HOME).written(PH_BRIBES_HOME),
    Field::bit("bribesChoiceAway", W1, B_BRIBES_AWAY).written(PH_BRIBES_AWAY),
    Field::bit("useStarOfTheShow", W1, B_STAR).written(PH_STAR),
    // (After the bribe questions: the failed bribes' team is read from their `Entry::phase`.)
    Field::new("playerIdsArgued", ARGUED, FieldKind::TeamSet(true), 0),
    Field::new("playerIdsFailedBribe", FAILED, FieldKind::TeamSet(false), 0),
];
pub const UNSET: &[&str] = &["playerIdsNaturalOnes"];

/// The engine step's fields for one execution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub half: i16,
    pub turn_nr: i16,
    /// `touchdown_player_id`, `NO_SLOT` for none.
    pub scorer: Slot,
    pub next_sequence_pushed: bool,
    pub remove_used_secret_weapons: bool,
    pub new_half: bool,
    pub end_game: bool,
    pub within: bool,
    pub touchdown: Option<bool>,
    /// Home, away.
    pub argue: [Option<bool>; 2],
    pub bribes: [Option<bool>; 2],
    pub star: Option<bool>,
    /// A bit a team slot; home, away.
    pub argued: [u32; 2],
    pub failed: [u32; 2],
}

pub fn state_of(e: &Entry) -> State {
    let (w0, w1) = (e.p[W0] as u16, e.p[W1] as u16);
    let bit = |b: u8| w1 >> b & 1 == 1;
    let opt = |b: u8, ph: u8| if e.phase & ph != 0 { Some(bit(b)) } else { None };
    let scorer = (w0 >> SCORER_SHIFT) & ((1 << SCORER_BITS) - 1);
    State {
        half: (w0 & ((1 << HALF_BITS) - 1)) as i16,
        turn_nr: ((w0 >> TURN_SHIFT) & ((1 << TURN_BITS) - 1)) as i16,
        scorer: if scorer == 0 { NO_SLOT } else { (scorer - 1) as Slot },
        next_sequence_pushed: bit(B_NEXT_SEQUENCE_PUSHED),
        remove_used_secret_weapons: bit(B_REMOVE_USED_SECRET_WEAPONS),
        new_half: bit(B_NEW_HALF),
        end_game: bit(B_END_GAME),
        within: bit(B_WITHIN),
        touchdown: opt(B_TOUCHDOWN, PH_TOUCHDOWN),
        argue: [opt(B_ARGUE_HOME, PH_ARGUE_HOME), opt(B_ARGUE_AWAY, PH_ARGUE_AWAY)],
        bribes: [opt(B_BRIBES_HOME, PH_BRIBES_HOME), opt(B_BRIBES_AWAY, PH_BRIBES_AWAY)],
        star: opt(B_STAR, PH_STAR),
        argued: argued_of(e),
        failed: failed_of(e),
    }
}

/// Writes the state to the entry. `false`: a value the payload cannot hold (nothing written).
pub fn store(e: &mut Entry, s: &State) -> bool {
    if !(0..1 << HALF_BITS).contains(&s.half) || !(0..1 << TURN_BITS).contains(&s.turn_nr) {
        return false;
    }
    if !set_fits(s.argued) || !set_fits(s.failed) {
        return false;
    }
    let scorer = if s.scorer == NO_SLOT { 0 } else { s.scorer as u16 + 1 };
    e.p[W0] = (s.half as u16 | (s.turn_nr as u16) << TURN_SHIFT | scorer << SCORER_SHIFT) as i16;
    let mut w1 = 0u16;
    let mut phase = e.phase & !PH_LOADED;
    for (b, v) in [
        (B_NEXT_SEQUENCE_PUSHED, s.next_sequence_pushed),
        (B_REMOVE_USED_SECRET_WEAPONS, s.remove_used_secret_weapons),
        (B_NEW_HALF, s.new_half),
        (B_END_GAME, s.end_game),
        (B_WITHIN, s.within),
    ] {
        w1 |= (v as u16) << b;
    }
    for (b, ph, v) in [
        (B_TOUCHDOWN, PH_TOUCHDOWN, s.touchdown),
        (B_ARGUE_HOME, PH_ARGUE_HOME, s.argue[0]),
        (B_ARGUE_AWAY, PH_ARGUE_AWAY, s.argue[1]),
        (B_BRIBES_HOME, PH_BRIBES_HOME, s.bribes[0]),
        (B_BRIBES_AWAY, PH_BRIBES_AWAY, s.bribes[1]),
        (B_STAR, PH_STAR, s.star),
    ] {
        if let Some(v) = v {
            phase |= ph;
            w1 |= (v as u16) << b;
        }
    }
    e.p[W1] = w1 as i16;
    e.phase = phase;
    put_sets(e, 0);
    put_argued(e, s.argued);
    put_failed(e, s.failed);
    true
}

/// `Game::set_turn_mode`: the mode, and the mode before it as the last one.
pub fn set_turn_mode(pos: &mut Position, mode: TurnMode) {
    let g = &mut pos.g;
    let old = if g.turn_mode_null { None } else { Some(g.turn_mode) };
    if old == Some(mode) {
        return;
    }
    g.turn_mode = mode;
    g.turn_mode_null = false;
    if old.is_some() {
        g.last_turn_mode = old;
    }
}

/// `UtilServerSteps.checkTouchdown`. `StepEndTurn::check_touchdown` (`in_bounds` false) asks
/// only the end zone's column; `util_server_steps::check_touchdown` (`in_bounds` true) asks the
/// end zone's bounds. BB2025 has no movement in the end zone, so the blood lust guard of the
/// second never holds.
pub fn check_touchdown(pos: &Position, in_bounds: bool) -> bool {
    let g = &pos.g;
    if !g.ball_in_play || g.ball_moving || g.ball.is_none() {
        return false;
    }
    let carrier = pos.board.player_at(g.ball);
    if carrier == NO_SLOT {
        return false;
    }
    let Some(ps) = pos.board.state(carrier) else { return false };
    if ps.is_prone_or_stunned() {
        return false;
    }
    if in_bounds && !g.ball.is_on_pitch() {
        return false;
    }
    if is_home_slot(carrier) {
        g.ball.x == FIELD_WIDTH - 1
    } else {
        g.ball.x == 0
    }
}

/// The skills `refresh_players_for_turn_start` makes unused: usage type ONCE_PER_TURN (usable
/// every turn and not REGULAR) and ONCE_PER_TURN_BY_TEAM_MATE (BB2025 has no SPECIAL skill, so
/// these are the skills whose effects are not removed at the end of a turn).
pub const PER_TURN_SKILLS: SkillSet = {
    let mut m = [0u64; 4];
    let mut i = 0;
    while i < 4 {
        m[i] = (SKILLS_USABLE_EVERY_TURN[i] & !SKILLS_USAGE_REGULAR[i]) | !SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN[i];
        i += 1;
    }
    // The last word holds the ids from 192 up.
    m[3] &= (1u64 << (crate::enums::SkillId::COUNT - 192)) - 1;
    SkillSet(m)
};

/// `TurnData::reset_for_turn` (the quick snap bonus and the eligibility cache are not held).
fn reset_for_turn(t: &mut TurnData) {
    t.blitzing = crate::board::NO_SLOT;
    t.flags &= !(td::BLITZ_USED
        | td::FOUL_USED
        | td::REROLL_USED
        | td::HAND_OVER_USED
        | td::PASS_USED
        | td::TTM_USED
        | td::KTM_USED
        | td::BOMB_USED
        | td::SECURE_THE_BALL_USED
        | td::PUNT_USED);
    t.acted = 0;
}

/// `Game::start_turn`.
pub(crate) fn start_turn(pos: &mut Position) {
    pos.g.pass_coordinate = Coord::NONE;
    pos.g.original_bombardier = NO_SLOT;
    pos.g.throw_two_bombs = None;
    pos.g.allow_move_after_bomb = false;
    pos.acting = Acting::NONE;
    reset_for_turn(&mut pos.turn[0]);
    reset_for_turn(&mut pos.turn[1]);
    pos.g.thrower = NO_SLOT;
    pos.g.thrower_action = None;
    pos.g.defender = NO_SLOT;
    pos.g.defender_action = None;
    pos.g.timeout_enforced = false;
    pos.g.concession_possible = true;
    pos.g.last_defender = NO_SLOT;
}

/// (F17.2 W2) The turns-played half of `mark_played_and_secret_weapons`, for the host carry: in
/// REGULAR mode every player of the playing team whose state can be set up next drive and is
/// not RESERVE gets `playerResult.turnsPlayed += 1`. Only on recording dice, before the mark.
fn record_turns_played<D: Dice>(pos: &Position, dice: &mut D) {
    use crate::report::{stat, Rep, Res};
    if pos.g.turn_mode != TurnMode::Regular {
        return;
    }
    let mut left = pos.board.state_slots();
    while left != 0 {
        let s = left.trailing_zeros() as usize;
        left &= left - 1;
        if let Some(ps) = pos.board.state(s as Slot) {
            if ps.can_be_set_up_next_drive() && ps.base() != RESERVE && is_home_slot(s as Slot) == pos.g.home_playing {
                dice.report(Rep::Res(Res::Add { slot: s as Slot, stat: stat::TURNS_PLAYED, n: 1 }));
            }
        }
    }
}

/// `UtilServerGame::mark_played_and_secret_weapons`: in REGULAR and KICKOFF mode every player
/// whose state can be set up next drive and is not RESERVE, with `getsSentOffAtEndOfDrive`,
/// is marked as having used a secret weapon. (Turns played: a record for the host carry,
/// [`record_turns_played`].)
pub(crate) fn mark_played_and_secret_weapons(pos: &mut Position) {
    if !matches!(pos.g.turn_mode, TurnMode::Regular | TurnMode::Kickoff) {
        return;
    }
    // The slots with a state, in slot order.
    let mut left = pos.board.state_slots();
    while left != 0 {
        let s = left.trailing_zeros() as usize;
        left &= left - 1;
        if let Some(ps) = pos.board.state(s as Slot) {
            if ps.can_be_set_up_next_drive()
                && ps.base() != RESERVE
                && pos.players[s].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE)
            {
                pos.g.secret_weapon_used[s / crate::board::TEAM_SLOTS] |= 1 << (s % crate::board::TEAM_SLOTS);
            }
        }
    }
}

/// `UtilPlayer::refresh_players_for_turn_start` with the BB2025 enhancement lists (Wisdom of
/// the White Dwarf for everybody, Baleful Hex for a player that is not set active).
pub(crate) fn refresh_players_for_turn_start(pos: &mut Position) -> Result<(), Unported> {
    let home_playing = pos.g.home_playing;
    // The Wisdom enhancement goes from every player: the one a position holds is its table's
    // (`Players::wisdom`; nothing below reads the skill it granted). (m37, class a) A table with
    // the grant always knows the table without it (`acting::cleanup_granted_skills_on_deselect`).
    if pos.players.wisdom().is_some() {
        let removed = pos.players.unwisdom();
        debug_assert!(removed, "a Wisdom table that does not know the table without the grant");
    }
    const PER_TURN_USED: crate::state::UsedSet = crate::state::UsedSet::of_lossy(&PER_TURN_SKILLS);
    for u in pos.used.iter_mut() {
        u.remove_all(&PER_TURN_USED);
    }
    // The slots with a state, in slot order (a pass sets states and takes none away).
    let mut left = pos.board.state_slots();
    while left != 0 {
        let slot = left.trailing_zeros() as Slot;
        left &= left - 1;
        let Some(ps) = pos.board.state(slot) else { continue };
        let is_home = is_home_slot(slot);
        let on_team_from_last_turn = !is_home && home_playing;
        let set_active = on_team_from_last_turn || !pos.has_to_miss_turn(slot);
        let base = ps.base();
        let new = if base == BLOCKED || base == MOVING || base == FALLING || base == HIT_ON_GROUND {
            Some(ps.change_base(STANDING).change_active(set_active))
        } else if base == STANDING || base == PRONE {
            Some(ps.change_active(set_active))
        } else if base == STUNNED && is_home == home_playing {
            Some(ps.change_base(PRONE).change_active(false))
        } else {
            None
        };
        let new = match new {
            Some(n) if n.has_used_pro() => Some(n.change_used_pro(false)),
            Some(n) => Some(n),
            None if ps.has_used_pro() => Some(ps.change_used_pro(false)),
            None => None,
        };
        // (A state that stays as it is needs no write: `Board::set_state` with the state a
        // player has changes nothing, the derived sets are functions of the states.)
        if let Some(n) = new {
            if n != ps {
                pos.board.set_state(slot, n);
            }
        }
        // The Baleful Hex enhancement is removed here: the overlay entry. (m37 round 9, class a:
        // a table never holds the property. No skill of the skill table carries hasToMissTurn,
        // only `StepBalefulHex`'s enhancement grants it, which the fast core keeps as the
        // overlay entry `ov::HEX` (a frog keeps the entry, `special_effect::zap_player`), and the
        // bridge loads it as that entry and refuses a table player holding the property
        // otherwise (`convert::split_overlay`).)
        if !set_active {
            if pos.players[slot as usize].has_prop(prop::HAS_TO_MISS_TURN) {
                debug_assert!(false, "a table player with hasToMissTurn");
                return Err(Unported("baleful hex removal"));
            }
            pos.g.overlay.remove(slot, crate::state::ov::HEX);
        }
    }
    Ok(())
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    // The machine starts a step once; a step that ran before waits and gets `command`.
    // (m37, class a) The sequences build the step with an empty payload, `set_param` stores
    // nothing, and the bridge loads a step only while it waits (it gets `command`): the entry
    // is empty here. The store cannot fail (no argued or failed player yet, the half at most
    // 3, the turn under 64): debug assertions.
    debug_assert!(e.p == [0; crate::stack::PAYLOAD] && e.phase & PH_LOADED == 0, "EndTurn started twice");
    let mut s = state_with(e, fx.conts());
    s.turn_nr = pos.turn[!pos.g.home_playing as usize].turn_nr;
    s.half = pos.g.half as i16;
    let stored = store_with(e, &s, fx);
    debug_assert!(stored, "EndTurn: half {} turn {}", s.half, s.turn_nr);
    set_ending_home(e, pos.g.home_playing);
    if matches!(
        pos.g.turn_mode,
        TurnMode::Blitz
            | TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::IllegalSubstitution
            | TurnMode::Swarming
            | TurnMode::DumpOffPassBlock
    ) {
        fx.publish(ParamKey::EndTurn, 1);
        return Flow::Next;
    }
    let touchdown = check_touchdown(pos, false);
    let scorer = if touchdown { pos.board.player_at(pos.g.ball) } else { NO_SLOT };
    // Star of the Show: the skill-use prompt (the touchdown kept, the step waits; 12-26).
    if touchdown && pos.has_unused_prop(scorer, prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN) {
        s.touchdown = Some(true);
        let stored = store_with(e, &s, fx);
        debug_assert!(stored, "EndTurn: the touchdown store");
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
        }
        return Flow::Continue;
    }
    rest(ctx, e, fx, s, touchdown, scorer)
}

/// The Star of the Show answer (`handle_command`'s CLIENT_USE_SKILL, 12-26): the scorer on the
/// ball square with the skill unused, the skill the answer names: `useStarOfTheShow` is the
/// answer, an accepted skill is marked used; then `execute_step` on. Any other command asks
/// again (the step waits).
fn star_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx, mut s: State) -> Flow {
    let pos = &mut ctx.pos;
    let scorer = pos.board.player_at(pos.g.ball);
    if scorer == NO_SLOT || !pos.has_unused_prop(scorer, prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN) {
        return Flow::Unported;
    }
    // `execute_step`'s hide; another answer asks again.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    if a.kind != act::USE_SKILL || a.b != SkillId::StarOfTheShow as i16 {
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
        }
        return Flow::Continue;
    }
    let used = a.a != 0;
    s.star = Some(used);
    if used {
        pos.used[scorer as usize].insert(SkillId::StarOfTheShow);
    }
    rest(ctx, e, fx, s, true, scorer)
}

/// The scorer the waiting step asks the Star of the Show question (`command`'s first arm: the
/// touchdown kept, no answer yet, nothing pushed), for the legal lists and the decider (the
/// engine's DialogSkillUseParameter names him: his coach answers). `None`: no such wait.
pub fn star_waiting(pos: &Position, e: &Entry) -> Option<Slot> {
    let s = state_of(e);
    if s.next_sequence_pushed || s.touchdown != Some(true) || s.star.is_some() || s.within {
        return None;
    }
    let scorer = pos.board.player_at(pos.g.ball);
    (scorer != NO_SLOT && (scorer as usize) < crate::board::SLOTS).then_some(scorer)
}

/// `execute_step` after the Star of the Show question: the turn ends, the next sequence.
fn rest<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, mut s: State, touchdown: bool, scorer: Slot) -> Flow {
    let pos = &mut ctx.pos;
    // `isHomeTurnEnding`: the team whose turn ends (the Star of the Show re-roll is its own),
    // captured at the start (`start`); the play has not changed since.
    let ending_home = ending_home(e).unwrap_or(pos.g.home_playing);
    if D::RECORDS {
        record_turns_played(pos, &mut ctx.dice);
    }
    mark_played_and_secret_weapons(pos);
    let mut new_half = pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8;
    let scorer_home = touchdown && is_home_slot(scorer);
    let off_turn_touchdown = touchdown && scorer_home != pos.g.home_playing;
    if off_turn_touchdown {
        // The scorer's team gets a turn more, and the half is asked again.
        let (own, other) = (!scorer_home as usize, scorer_home as usize);
        new_half = pos.turn[own].turn_nr + 1 >= 8 && pos.turn[other].turn_nr >= 8;
    }
    let drive_end = touchdown || new_half;
    // (Class a, m37) A half ends without a touchdown only at the end of a REGULAR turn: the
    // turn counters grow only there (and at the end of a kick-off, whose receiving team cannot
    // have played its eighth turn while the kicking team has, nor can a touchdown's kick-off
    // follow both teams' eighth turns: that is the half's end), and the skipped modes never
    // come here.
    debug_assert!(!new_half || touchdown || pos.g.turn_mode == TurnMode::Regular, "a half ending in {:?}", pos.g.turn_mode);
    // (Class c) The drive end of a game no bb2025 comparison fields: conceded or in admin mode,
    // a bb2020 partner (Two for One) or once-per-half skill used.
    if drive_end && !drive_end_is_fielded(pos, new_half) {
        debug_assert!(false, "a conceded or admin-mode game, Two for One and the fallback once-per-half skills are refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // (m37 r15, class c) A zapped player the conversion does not hold (`drive_end_unheld`: more
    // zapped players than `players::ZAP_HELD`, or a zapped player whose temporaries it does not
    // read) is refused at entry (`entry::class_c`).
    if drive_end && pos.g.drive_end_unheld {
        debug_assert!(false, "a zapped player the conversion does not hold is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // The zapped players' unzap table (the position's representation). (m37 lane T r16, class
    // a) With the entry gate passed (`drive_end_unheld` false) each way the unzap of the table
    // fails is impossible:
    // - a Wisdom grant whose table without it is not known: every maker of a Wisdom table sets
    //   `wbase` (`derive` Change::Wisdom / WisdomKept, `TableX::build_wisdom`, the conversion's
    //   `keep_wisdom_table` / `keep_both_table`);
    // - a zapped player without an entry who is not a frog: the zap sets the bit and takes the
    //   entry together (`special_effect::zap_player`), the unzap keeps the bit only on a frog put
    //   back (`unzap_players`), and the conversion's bits are the engine's `zapped` players,
    //   whose list entry is held (`zap_entries`) or who are a ZappedPlayer for good (the frog's
    //   skills and ST / AG / PA, which no temporary changes: `is_frog`);
    // - a grant on a zapped slot: a tracked grant's holder is never zapped (`zap_player`, class a
    //   since r18) and a frog has no tracked skill; the Wisdom grant is taken away first (above);
    // - the table without the grant not known: every grant table has `base` (`derive`
    //   Change::Tracked, `TableX::build_granted`, the conversion's tables);
    // - no table maker, or the maker refusing: zap entries come only from a zap (made through
    //   the maker) or from the conversion (`players_of` registers it, the bridge's table decoder
    //   goes through it); the maker refuses only an invalid raise (`Raise::valid`), and the
    //   unzap's raise is a valid one with entries cleared and the raised cells taken away;
    // - the grant not made again: the holder's slot is not zapped, so the unzapped root holds
    //   him as before with his one tracked skill (`derive` Change::Tracked gives the same table).
    if drive_end && !drive_end_unzap_is_held(pos) {
        debug_assert!(false, "the drive end's unzap of a table the entry holds");
        return Flow::Unported;
    }
    // (The skipped modes took BLITZ.)
    if pos.g.turn_mode == TurnMode::Regular {
        pos.g.stalling = false;
        let home = pos.g.home_playing;
        if pos.turn[!home as usize].turn_nr >= 1 {
            if home {
                pos.g.home_additional_assists = 0;
            } else {
                pos.g.away_additional_assists = 0;
            }
        }
        pos.turn[!home as usize].cheering_fans_block_assist =
            if home { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    }
    // `active_shadowers.clear()`: at every end of a turn the skipped modes do not take.
    pos.clear_shadowers();
    if touchdown {
        // (F17.2 W2) The scorer's `playerResult.touchdowns += 1`, for the host carry.
        if D::RECORDS && scorer != NO_SLOT {
            use crate::report::{stat, Rep, Res};
            ctx.dice.report(Rep::Res(Res::Add { slot: scorer, stat: stat::TOUCHDOWNS, n: 1 }));
        }
        pos.g.score[!scorer_home as usize] += 1;
        pos.g.home_playing = scorer_home;
        if off_turn_touchdown {
            pos.active_turn().turn_nr += 1;
        }
        set_turn_mode(pos, TurnMode::Setup);
        pos.g.setup_offense = false;
    } else {
        match pos.g.turn_mode {
            TurnMode::Kickoff => {
                pos.g.home_playing = !pos.g.home_playing;
                let t = pos.active_turn();
                t.turn_nr += 1;
                t.set_flag(td::TURN_STARTED, false);
                t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
                set_turn_mode(pos, TurnMode::Regular);
            }
            TurnMode::Regular => {
                if new_half {
                    set_turn_mode(pos, TurnMode::Setup);
                    pos.g.setup_offense = false;
                } else {
                    pos.g.home_playing = !pos.g.home_playing;
                    pos.active_turn().turn_nr += 1;
                }
                let t = pos.active_turn();
                t.set_flag(td::TURN_STARTED, false);
                t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
            }
            // Any other mode (a Quick Snap's, slann v underworld 63512 d130) keeps the play and
            // the turn and goes on to the Kickoff sequence (`push_next_sequence`).
            _ => {}
        }
    }
    if refresh_players_for_turn_start(pos).is_err() {
        return Flow::Unported;
    }
    pos.move_squares.clear();
    if !new_half && touchdown {
        pos.g.ball = Coord::NONE;
        pos.g.ball_in_play = false;
        reset_used(pos, &ONCE_PER_DRIVE_SKILLS);
    }
    // `push_next_sequence`.
    // The end of the second half: `end_game`, the EndGame sequence is pushed at the end and no
    // half starts. Drawn with overtime (`draw_with_overtime`, with the score of this
    // touchdown): the overtime kick-off with its coin toss. The end of overtime: `end_game`.
    let overtime_tie = draw_with_overtime(pos);
    let end_game = new_half && (pos.g.half > 2 || (pos.g.half > 1 && !overtime_tie));
    // A touchdown in overtime with OVERTIME_GOLDEN_GOAL (`touchdown_ends_game`): the EndGame
    // sequence here, and no secret weapons removal flag.
    let golden_goal = !new_half && touchdown && pos.g.half == 3 && pos.g.options & opt::OVERTIME_GOLDEN_GOAL != 0;
    let ask_after_roll = pos.g.options & opt::ASK_FOR_KICK_AFTER_ROLL != 0;
    // `push_next_sequence`'s third arm: no drive end, a turn of a mode other than REGULAR
    // (after the KICKOFF arm above: a Quick Snap's, slann v underworld 63512 d130) ends in a
    // kick-off too, with the secret weapons removal flag.
    let other_mode_kickoff = !drive_end && pos.g.turn_mode != TurnMode::Regular;
    if end_game {
        // (The engine pushes it in its last pass; a game that ends asks nothing, so the first
        // pass is the last.)
        crate::seqs::end_game(fx);
    } else if golden_goal {
        crate::seqs::end_game(fx);
    } else if new_half {
        // Half 1 ends (the kick-off), or half 2 drawn with overtime (with the coin toss).
        crate::seqs::kickoff(fx, pos.g.half == 2, ask_after_roll);
    } else if drive_end || other_mode_kickoff {
        // A touchdown, or a turn of another mode: the kick-off.
        crate::seqs::kickoff(fx, false, ask_after_roll);
    } else {
        super::init_inducement::inducement(fx, super::init_inducement::phase::START_OF_OWN_TURN, pos.g.home_playing, false);
    }
    s.touchdown = Some(touchdown);
    s.star = Some(s.star == Some(true));
    s.scorer = scorer;
    s.next_sequence_pushed = true;
    s.new_half = new_half;
    s.end_game = end_game;
    // `push_next_sequence`: with every kick-off it pushes.
    s.remove_used_secret_weapons = (drive_end || other_mode_kickoff) && !end_game && !golden_goal;
    // `report_secret_weapons_used`, at every drive end (the end of the game too).
    if drive_end {
        report_secret_weapons_used(ctx);
    }
    finish(ctx, e, fx, &mut s, Some(ending_home))
}

/// `handle_command`: the Star of the Show answer while the step waits for it; else the answer to
/// the open secret-weapon gate, then `execute_step` from the gates on
/// (`withinSecretWeaponHandling`).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let mut s = state_with(e, fx.conts());
    if !s.next_sequence_pushed && s.touchdown == Some(true) && s.star.is_none() && !s.within {
        let before = (ctx.pos, *e);
        let flow = star_answer(ctx, e, a, fx, s);
        if flow == Flow::Unported {
            (ctx.pos, *e) = before;
        }
        return flow;
    }
    // The gates wait after the first pass at a drive end that is not the end of the game. (A
    // step waiting for the Star of the Show answer has pushed nothing yet.)
    // (m37 r9) With the Star of the Show re-roll to grant too: the team it goes to is the held
    // `isHomeTurnEnding`.
    if !s.next_sequence_pushed
        || s.star.is_none()
        || s.end_game
        || !(s.new_half || s.touchdown == Some(true))
        || s.touchdown.is_none()
        // A step entered at the gate (converted from the engine) has not asked
        // `drive_end_is_held`: the zapped players' unzap is still not held.
        || ctx.pos.g.drive_end_unheld
        || !unzap_is_held(&ctx.pos)
    {
        return Flow::Unported;
    }
    // The gate that waits: the first without a value, in the order `secret_weapon_gates` asks.
    let (bribe, home) = if s.argue[1].is_none() {
        (false, false)
    } else if s.argue[0].is_none() {
        (false, true)
    } else if s.bribes[1].is_none() {
        (true, false)
    } else if s.bribes[0].is_none() {
        (true, true)
    } else {
        return Flow::Unported;
    };
    // The players the answer names, in its order.
    let mut named = [NO_SLOT; crate::geom::Path::CAP];
    let n = match a.kind {
        act::ARGUE_THE_CALL | act::USE_BRIBE => {
            if a.a != 0 {
                named[0] = (a.a - 1) as Slot;
            }
            (a.a != 0) as usize
        }
        act::ARGUE_PLAYERS | act::BRIBE_PLAYERS => {
            let squares = a.path.as_slice();
            let mut i = 0;
            while i < squares.len() {
                named[i] = squares[i].x as Slot;
                i += 1;
            }
            squares.len()
        }
        _ => return Flow::Unported,
    };
    let is_bribe = matches!(a.kind, act::USE_BRIBE | act::BRIBE_PLAYERS);
    if is_bribe != bribe {
        return Flow::Unported;
    }
    // A player of the other team is skipped by the engine but kept in its sets: not held.
    // (More players than a set holds: `store` refuses.)
    for slot in &named[..n] {
        if *slot as usize >= SLOTS || is_home_slot(*slot) != home {
            return Flow::Unported;
        }
    }
    // `execute_step`'s hide.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    // `execute_step`: the turn number (and `isHomeTurnEnding`) is captured again while it is 0.
    if s.turn_nr == 0 {
        s.turn_nr = ctx.pos.turn[!ctx.pos.g.home_playing as usize].turn_nr;
        s.half = ctx.pos.g.half as i16;
        set_ending_home(e, ctx.pos.g.home_playing);
    }
    let answered = if bribe {
        // The answer counts when the team's set holds the named inducement "bribes" with the
        // usage AVOID_BAN; with a bribe left (the question was asked) it does.
        match bribes_left(&ctx.pos, home) {
            Some(left) if left > 0 => {}
            _ => return Flow::Unported,
        }
        s.within = true;
        use_secret_weapon_bribes(ctx, &mut s, home, &named[..n])
    } else {
        let r = argue_the_call(ctx, &mut s, home, &named[..n]);
        s.within = true;
        r
    };
    if answered.is_err() {
        return Flow::Unported;
    }
    let ending = ending_home(e);
    finish(ctx, e, fx, &mut s, ending)
}

/// The uses the team's bribes have left (`Inducement::get_uses_left`); `None` while the set
/// does not hold them as the one inducement "bribes".
fn bribes_left(pos: &Position, home: bool) -> Option<i8> {
    let t = &pos.turn[!home as usize];
    if t.bribes_used < 0 {
        return None;
    }
    Some(if t.bribes > t.bribes_used { t.bribes - t.bribes_used } else { 0 })
}

#[inline]
fn weapon_flag(pos: &Position, slot: Slot) -> bool {
    pos.g.secret_weapon_used[slot as usize / TEAM_SLOTS] >> (slot as usize % TEAM_SLOTS) & 1 == 1
}

#[inline]
fn clear_weapon_flag(pos: &mut Position, slot: Slot) {
    pos.g.secret_weapon_used[slot as usize / TEAM_SLOTS] &= !(1 << (slot as usize % TEAM_SLOTS));
}

/// `StepEndTurn::report_secret_weapons_used`: per player marked as having used a secret weapon
/// (home team first) whose weapon has a penalty value, 2d6; the mark stays when the total
/// reaches the value. A weapon without a value keeps its mark without a roll.
fn report_secret_weapons_used<D: Dice>(ctx: &mut Ctx<D>) {
    use crate::report::Rep;
    let mut s = 0;
    let mut items = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        if !weapon_flag(&ctx.pos, slot) {
            continue;
        }
        let p = &ctx.pos.players[slot as usize];
        let penalty = p.weapon_penalty as i32;
        let has = p.has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE);
        if has && penalty > 0 {
            let total = ctx.dice.d6(RollKind::Other) + ctx.dice.d6(RollKind::Other);
            if total < penalty {
                clear_weapon_flag(&mut ctx.pos, slot);
            }
            // `reportBan.add(player, total, banned)`.
            if D::RECORDS {
                ctx.dice.report(Rep::SecretWeaponBanItem { slot, roll: total as i8, banned: total >= penalty });
                items += 1;
            }
        } else if has && D::RECORDS {
            // `reportBan.add(player, 0, true)`: the weapon without a penalty value.
            ctx.dice.report(Rep::SecretWeaponBanItem { slot, roll: 0, banned: true });
            items += 1;
        }
    }
    // `ReportSecretWeaponBan`, added when it lists a player.
    if D::RECORDS && items > 0 {
        ctx.dice.report(Rep::SecretWeaponBan);
    }
}

/// `StepEndTurn::secret_weapon_player_ids` (bb2025): the team's players marked as having used a
/// secret weapon that are no casualty and not banned, as a bit a team slot. A player with an
/// unused skill that ignores the first send-off (I'll be back!) spends it here instead: the
/// mark is taken away and the skill is used.
fn secret_weapon_players<D: Dice>(pos: &mut Position, dice: &mut D, home: bool) -> Result<u32, Unported> {
    let base = if home { 0 } else { TEAM_SLOTS };
    let mut out = 0u32;
    let mut i = 0;
    while i < TEAM_SLOTS {
        let slot = (base + i) as Slot;
        i += 1;
        if !weapon_flag(pos, slot) {
            continue;
        }
        // No state: removed (`unwrap_or(true)`).
        let Some(state) = pos.board.state(slot) else { continue };
        if state.is_casualty() || state.base() == BANNED {
            continue;
        }
        // The first unused skill of the player with the property.
        let p = &pos.players[slot as usize];
        let mut ignore = None;
        if p.has_prop(prop::IGNORE_FIRST_SECRET_WEAPON_SENT_OFF) {
            let mut k = 0;
            while k < SkillId::COUNT {
                let sk = SkillId::ALL[k];
                k += 1;
                if p.has_skill(sk)
                    && !pos.used[slot as usize].has(sk)
                    && skill_props(sk).has(prop::IGNORE_FIRST_SECRET_WEAPON_SENT_OFF)
                {
                    ignore = Some(sk);
                    break;
                }
            }
        }
        match ignore {
            Some(sk) => {
                clear_weapon_flag(pos, slot);
                pos.used[slot as usize].insert(sk);
                // `ReportSkillUse(player, skill, true, IGNORE_SENT_OFF)`.
                if D::RECORDS {
                    use crate::report::{su, Rep};
                    dice.report(Rep::SkillUse { slot, skill: sk, used: true, use_: su::IGNORE_SENT_OFF, null_skill: false });
                }
            }
            None => out |= 1 << (slot as usize % TEAM_SLOTS),
        }
    }
    Ok(out)
}

/// `players_for_argue`.
fn players_for_argue<D: Dice>(pos: &mut Position, dice: &mut D, s: &State, home: bool) -> Result<u32, Unported> {
    Ok(secret_weapon_players(pos, dice, home)? & !s.argued[!home as usize])
}

/// `players_for_bribe`.
fn players_for_bribe<D: Dice>(pos: &mut Position, dice: &mut D, s: &State, home: bool) -> Result<u32, Unported> {
    Ok(secret_weapon_players(pos, dice, home)? & !s.failed[!home as usize])
}

/// `ask_for_argue_the_call`: the question is asked with the option on, a weapon left to argue
/// for and the coach not banned.
fn ask_for_argue_the_call<D: Dice>(pos: &mut Position, dice: &mut D, s: &State, home: bool) -> Result<bool, Unported> {
    if pos.g.options & opt::ARGUE_THE_CALL == 0 {
        return Ok(false);
    }
    let players = players_for_argue(pos, dice, s, home)?;
    let asked = players != 0 && !pos.turn[!home as usize].flag(td::COACH_BANNED);
    // `DialogArgueTheCallParameter`, the timer stopped for the team not playing.
    if D::RECORDS && asked {
        crate::report::show_dialog(dice, crate::report::dialog_id::ARGUE_THE_CALL, pos.g.home_playing != home);
    }
    Ok(asked)
}

/// `ask_for_secret_weapon_bribes`: the question is asked with a weapon left to bribe for and a
/// bribe left.
fn ask_for_secret_weapon_bribes<D: Dice>(pos: &mut Position, dice: &mut D, s: &State, home: bool) -> Result<bool, Unported> {
    if players_for_bribe(pos, dice, s, home)? == 0 {
        return Ok(false);
    }
    match bribes_left(pos, home) {
        None => {
            // (a) Only the bridge's converter of a running engine game sets `bribes_used`
            // below 0.
            debug_assert!(false, "bribes that are not held as the one inducement");
            Err(Unported("bribes that are not the one inducement"))
        }
        Some(left) => {
            // `DialogBribesParameter`, the timer stopped for the team not playing.
            if D::RECORDS && left > 0 {
                crate::report::show_dialog(dice, crate::report::dialog_id::BRIBES, pos.g.home_playing != home);
            }
            Ok(left > 0)
        }
    }
}

/// `argue_the_call` (bb2025), the answer to the argue question: the players are kept as
/// argued; the question is answered when nobody is left to argue for or nobody was named; a
/// d6 per player named while the coach is not banned.
fn argue_the_call<D: Dice>(ctx: &mut Ctx<D>, s: &mut State, home: bool, named: &[Slot]) -> Result<(), Unported> {
    let t = !home as usize;
    let provided = !named.is_empty();
    for slot in named {
        s.argued[t] |= 1 << (*slot as usize % TEAM_SLOTS);
    }
    if players_for_argue(&mut ctx.pos, &mut ctx.dice, s, home)? == 0 || !provided {
        s.argue[t] = Some(provided);
    }
    for slot in named {
        loop {
            if ctx.pos.turn[t].flag(td::COACH_BANNED) {
                break;
            }
            // The bonus and the re-roll of a team with several such inducements are not held.
            if ctx.pos.g.argue_unheld {
                // (m37 r12, class a, as in bribes.rs) Only the converter sets it, for a team
                // with two inducements of the usage ADD_TO_ARGUE_ROLL or REROLL_ARGUE. bb2025
                // has one type of each (biasedRef, briberyAndCorruption: ffb-model bb2025
                // inducement_collection.rs :65, :81), and a type is one inducement of the set.
                debug_assert!(false, "argue inducements that are not held");
                return Err(Unported("argue the call with several inducements of a usage"));
            }
            let roll = ctx.dice.d6(RollKind::Other);
            let friends = ctx.pos.g.friends_with_ref[t];
            let modified = if friends && roll > 1 { roll + 1 } else { roll } + ctx.pos.turn[t].argue_bonus as i32;
            // `ReportArgueTheCallRoll(player, successful, coachBanned, roll, false, friends,
            // biasedRefs)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::ArgueTheCall {
                    slot: *slot,
                    ok: modified > 5,
                    coach_banned: roll < 2,
                    roll: roll as i8,
                    stays_on_pitch: false,
                    friends,
                    biased_refs: ctx.pos.turn[t].argue_bonus as i8,
                });
            }
            if modified > 5 {
                clear_weapon_flag(&mut ctx.pos, *slot);
            }
            // The natural roll bans the coach (ARGUE_THE_CALL_NATURAL_BAN), so a natural 1 with
            // a Bribery and Corruption re-roll left is re-rolled at once (`re_roll_argue`: one
            // use, then `argue_the_call` for this player again).
            if roll == 1 && ctx.pos.turn[t].bribery_left > 0 {
                ctx.pos.turn[t].bribery_left -= 1;
                // `ReportBriberyAndCorruptionReRoll(team, "USED")`.
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::BriberyReRoll { team: t as u8, used: true });
                    crate::report::inducement(&mut ctx.dice, t == 0, crate::state::ity::BRIBERY_AND_CORRUPTION, crate::report::ind_op::USE, 1, 0);
                }
                if players_for_argue(&mut ctx.pos, &mut ctx.dice, s, home)? == 0 {
                    s.argue[t] = Some(true);
                }
                continue;
            }
            if roll < 2 {
                ctx.pos.turn[t].set_flag(td::COACH_BANNED, true);
            }
            break;
        }
    }
    Ok(())
}

/// `use_secret_weapon_bribes`, the answer to the bribe question: with enough bribes left one
/// is used per player named and a d6 rolled for each (a 1 fails; with
/// ONLY_ONE_BRIBE_PER_SEND_OFF the player is not offered again); the question is answered when
/// nobody is left to bribe for or nobody was named.
fn use_secret_weapon_bribes<D: Dice>(ctx: &mut Ctx<D>, s: &mut State, home: bool, named: &[Slot]) -> Result<(), Unported> {
    let t = !home as usize;
    let n = named.len();
    let Some(left) = bribes_left(&ctx.pos, home) else {
        // (a) As in `ask_for_secret_weapon_bribes`: in bb2025 only the "bribes" inducement has
        // AVOID_BAN, so the converter never marks them unheld.
        debug_assert!(false, "bribes that are not held as the one inducement");
        return Err(Unported("bribes that are not the one inducement"));
    };
    if n > 0 && left as usize >= n {
        ctx.pos.turn[t].bribes_used += n as i8;
        if D::RECORDS {
            // (F17.2 W2) `use_one_of` of the bribes, once per player named.
            crate::report::inducement(&mut ctx.dice, home, crate::state::ity::BRIBES, crate::report::ind_op::USE, n as i16, 0);
        }
        for slot in named {
            let roll = ctx.dice.d6(RollKind::Other);
            // `ReportBribesRoll(player, successful, roll)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::BribesRoll { slot: *slot, ok: roll > 1, roll: roll as i8 });
            }
            if roll > 1 {
                clear_weapon_flag(&mut ctx.pos, *slot);
            } else if ctx.pos.g.options & opt::ONLY_ONE_BRIBE_PER_SEND_OFF != 0 {
                s.failed[t] |= 1 << (*slot as usize % TEAM_SLOTS);
            }
        }
    }
    if players_for_bribe(&mut ctx.pos, &mut ctx.dice, s, home)? == 0 || n == 0 {
        s.bribes[t] = Some(n != 0);
        s.failed = [0; 2];
    }
    Ok(())
}

/// `secret_weapon_gates`: argue the call away, home, then the bribes away, home; each is asked
/// only at a drive end that is not the end of the game (`ask`). `Ok(true)`: a question waits.
/// (`re_roll_argue_failures` never has a natural one to ask for: see `argue_the_call`.)
fn secret_weapon_gates<D: Dice>(pos: &mut Position, dice: &mut D, s: &mut State, ask: bool) -> Result<bool, Unported> {
    // Away is 1, home is 0.
    if s.argue[1].is_none() {
        s.argue[1] = Some(false);
        if ask && ask_for_argue_the_call(pos, dice, s, false)? {
            s.argue[1] = None;
        }
    }
    if s.argue[0].is_none() && s.argue[1].is_some() {
        s.argue[0] = Some(false);
        if ask && ask_for_argue_the_call(pos, dice, s, true)? {
            s.argue[0] = None;
        }
    }
    let argued = s.argue[0].is_some() && s.argue[1].is_some();
    if s.bribes[1].is_none() && argued {
        s.bribes[1] = Some(false);
        if ask && ask_for_secret_weapon_bribes(pos, dice, s, false)? {
            s.bribes[1] = None;
        }
    }
    if s.bribes[0].is_none() && s.bribes[1].is_some() && argued {
        s.bribes[0] = Some(false);
        if ask && ask_for_secret_weapon_bribes(pos, dice, s, true)? {
            s.bribes[0] = None;
        }
    }
    Ok(s.argue[0].is_none() || s.argue[1].is_none() || s.bribes[0].is_none() || s.bribes[1].is_none())
}

/// `remove_used_secret_weapons`: every player still marked (home team first) loses the mark
/// and, unless he is a casualty or banned already, is BANNED and boxed.
fn remove_used_secret_weapons<D: Dice>(pos: &mut Position, dice: &mut D, turn: i16, half: i16) {
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        if !weapon_flag(pos, slot) {
            continue;
        }
        clear_weapon_flag(pos, slot);
        let Some(state) = pos.board.state(slot) else { continue };
        if state.is_casualty() || state.base() == BANNED {
            continue;
        }
        pos.board.set_state(slot, state.change_base(BANNED));
        put_player_into_box(pos, slot);
        // (F17.2 W2) The ban's send-to-box fields, by-player cleared (host carry); the turn and
        // half are the step's.
        if D::RECORDS {
            let reason = crate::report::box_reason::SECRET_WEAPON_BAN;
            dice.report(crate::report::Rep::Res(crate::report::Res::SendToBox { slot, reason, turn, half: half as i8, clear_by: true }));
        }
    }
}

/// `execute_step` from the secret-weapon gates on: the gates (a wait), then with all four
/// choices made the send-off, the end of the drive and the start of the turn.
fn finish<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, s: &mut State, ending_home: Option<bool>) -> Flow {
    let touchdown = s.touchdown == Some(true);
    let (new_half, end_game) = (s.new_half, s.end_game);
    let drive_end = touchdown || new_half;
    // The Star of the Show re-roll goes to the team whose turn ended (`isHomeTurnEnding`, held
    // in the entry since m37 r9; unset, the playing team, as the engine reads it).
    let star = drive_end && s.star == Some(true);
    let star_home = ending_home.unwrap_or(ctx.pos.g.home_playing);
    let grant = |pos: &mut Position| {
        let t = &mut pos.turn[!star_home as usize];
        t.rerolls += 1;
        t.reroll_show_star_one_drive += 1;
    };
    // `is_end_of_game`, with the half that ended (the half starts below) and the turn numbers
    // and the score after the touchdown; the engine asks it on every pass.
    let pos = &ctx.pos;
    let is_end_of_game = pos.g.half > 1
        && (new_half || (touchdown && pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8))
        && !(pos.g.half == 2 && draw_with_overtime(pos));
    let ask = drive_end && !is_end_of_game;
    match secret_weapon_gates(&mut ctx.pos, &mut ctx.dice, s, ask) {
        Err(_) => {
            // (a) The only refusal is `bribes_used` below 0, which only the bridge's converter
            // of a running engine game sets.
            debug_assert!(false, "bribes that are not held as the one inducement");
            return Flow::Unported;
        }
        Ok(true) => {
            // (m37 r15) The sets' players past team slot 16 go to the continuation entry
            // (`store_with`). (Class a) The half and the turn number were stored at the start
            // (`start`'s assertion) or loaded from the engine's step, and the gates change
            // neither.
            let stored = store_with(e, s, fx);
            debug_assert!(stored, "EndTurn: half {} turn {}", s.half, s.turn_nr);
            if !stored {
                return Flow::Unported;
            }
            return Flow::Continue;
        }
        Ok(false) => {}
    }
    if ask {
        remove_used_secret_weapons(&mut ctx.pos, &mut ctx.dice, s.turn_nr, s.half);
    }
    // The weather stays (WEATHER_MAGE_STAYS); BB2025 prayers all last until the end of the
    // game; cards are not held.
    // (F17.1) `ReportTurnEnd`, at every turn end, after its items.
    let (mut fainting, mut unzapped) = (0, 0);
    if drive_end {
        unzapped = unzap_players(&mut ctx.pos);
        fainting = recover_knockouts_and_fainting(ctx);
    }
    if D::RECORDS {
        let scorer = if touchdown { s.scorer } else { NO_SLOT };
        ctx.dice.report(crate::report::Rep::TurnEnd { scorer, fainting: fainting as i8, unzapped: unzapped as u8 });
    }
    if drive_end {
        let pos = &mut ctx.pos;
        // The Dodgy Snack lasts to the end of the drive.
        if pos.g.overlay.any() {
            pos.g.overlay.remove_kind(crate::state::ov::SNACK);
        }
        remove_rerolls_lasting_for_drive(pos, &mut ctx.dice, true, new_half);
        remove_rerolls_lasting_for_drive(pos, &mut ctx.dice, false, new_half);
        prepare_for_setup(pos, true);
        prepare_for_setup(pos, false);
        if new_half && pos.g.half <= 1 && !super::kickoff::update_player_state_dependent_properties(pos, &mut ctx.dice) {
            debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
    }
    let pos = &mut ctx.pos;
    // Granted just before `start_turn`, or after the half that starts below (whose start
    // resets the re-rolls).
    let half_starts = new_half && !end_game;
    // `ReportShowStarReRoll(touchdownPlayerId)` with each grant (F17.1).
    let star_scorer = if touchdown { s.scorer } else { NO_SLOT };
    if star && !half_starts {
        grant(pos);
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::ShowStarReRoll { scorer: star_scorer });
        }
    }
    let pos = &mut ctx.pos;
    start_turn(pos);
    if half_starts {
        start_half(pos, pos.g.half + 1);
        if star {
            grant(pos);
        }
        // `ReportStartHalf(half)` of `start_half` and its inducement reports, then the Star of
        // the Show report.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::StartHalf { half: ctx.pos.g.half });
            if ctx.pos.g.half <= 2 {
                // (F17.2 W2) `reset_inducements`: the Team Mascot's uses back to 0 in both sets
                // (the start of the first half needs none: nothing is used before it).
                for home in [true, false] {
                    crate::report::inducement(&mut ctx.dice, home, crate::state::ity::TEAM_MASCOT, crate::report::ind_op::RESET_USES, 0, 0);
                }
                report_half_inducements(&ctx.pos, &mut ctx.dice, false);
            }
            if star {
                ctx.dice.report(crate::report::Rep::ShowStarReRoll { scorer: star_scorer });
            }
        }
    }
    Flow::Next
}

/// (F17.1) The `ReportInducement(team, type, value)` reports of `StateMechanic::start_half`: with
/// `apothecaries` (half 1) `add_apothecaries` home then away (a wandering apothecary bought), then
/// `add_re_rolls` home then away (an extra team training bought).
pub fn report_half_inducements<D: Dice>(pos: &Position, dice: &mut D, apothecaries: bool) {
    use crate::state::ity;
    if apothecaries {
        for t in 0..2 {
            if pos.g.extra_apothecaries[t] > 0 {
                dice.report(crate::report::Rep::Inducement { team: t as u8, kind: ity::WANDERING_APOTHECARIES as u8, value: pos.g.extra_apothecaries[t] });
            }
        }
    }
    for t in 0..2 {
        if pos.g.extra_rerolls[t] > 0 {
            dice.report(crate::report::Rep::Inducement { team: t as u8, kind: ity::EXTRA_TEAM_TRAINING as u8, value: pos.g.extra_rerolls[t] });
        }
    }
}

/// The usage type ONCE_PER_DRIVE of BB2025 (`SkillFactory::usage_type_in`).
pub const ONCE_PER_DRIVE_SKILLS: [SkillId; 2] = [SkillId::BeerBarrelBash, SkillId::RaidingParty];

/// The usage type ONCE_PER_HALF of BB2025 in the generated table (`SkillFactory::usage_type_in`).
pub const ONCE_PER_HALF_SKILLS: [SkillId; 11] = [
    SkillId::BlastinSolvesEverything,
    SkillId::CatchOfTheDay,
    SkillId::FrenziedRush,
    SkillId::FuriousOutburst,
    SkillId::Leader,
    SkillId::MesmerisingDance,
    SkillId::PutridRegurgitation,
    SkillId::SlashingNails,
    SkillId::ThinkingMansTroll,
    SkillId::ViciousVines,
    SkillId::WatchOut,
];

/// Skills whose ONCE_PER_HALF comes from the hand-kept `SkillId::usage_type` only when the
/// generated BB2025 table has no row for them; a used one makes the new half unported.
const ONCE_PER_HALF_BY_FALLBACK: [SkillId; 3] = [SkillId::GhostlyFlames, SkillId::ThenIStartedBlastin, SkillId::IllCarryYou];

/// `Player::reset_used_skills_in` for every player.
fn reset_used(pos: &mut Position, skills: &[SkillId]) {
    let mut s = 0;
    while s < SLOTS {
        for k in skills {
            pos.used[s].remove(*k);
        }
        s += 1;
    }
}

/// `draw_with_overtime`: the OVERTIME option and the scores level.
fn draw_with_overtime(pos: &Position) -> bool {
    pos.g.options & opt::OVERTIME != 0 && pos.g.score[0] == pos.g.score[1]
}

/// Whether the unzap of this drive end is held: not, and so unported, for a zapped player whose
/// unzap the table does not hold (`unzap_is_held`, `Scalars::drive_end_unheld`).
///
/// (m37 round 11) The unzap ([`finish`]) runs after `refresh_players_for_turn_start` (below in
/// [`rest`]), which takes the Wisdom grant away: a frog who holds it is unzapped without it, as
/// the engine's is (its refresh removes the enhancement from the frog before `getFaintingCount`
/// puts the original back). So the unzap is asked of the table without the Wisdom grant. A
/// tracked skill enhancement is never a frog's (class a): the frog's skills are fixed
/// (`special_effect::zapped`) and no prayer gives a tracked skill (a star's special rule).
fn drive_end_unzap_is_held(pos: &Position) -> bool {
    if pos.g.drive_end_unheld {
        return false;
    }
    debug_assert!(pos.players.grant().is_none_or(|g| !pos.players.has_zap_entry(g.slot)), "a frog with a tracked skill enhancement");
    // The drive end takes a Wisdom grant away (`refresh_players_for_turn_start`) before its
    // unzap.
    unzap_is_held_in(&pos.players, pos.g.zapped)
}

/// Whether this drive end is one a bb2025 comparison fields (m37, class c): `false` for an end
/// of the game (the second half not drawn with overtime, the end of overtime, a golden goal) in
/// a conceded or admin-mode game, and at a new half for a Two for One partner
/// (`reducesLonerRollIfPartnerIsHurt`, a bb2020 star skill) or a used skill whose ONCE_PER_HALF
/// is the hand-kept fallback's (Ghostly Flames, Then I Started Blastin', I'll Carry You: no
/// bb2025 skill table has them).
fn drive_end_is_fielded(pos: &Position, new_half: bool) -> bool {
    if new_half {
        // The second half ends the game unless it is drawn with overtime; overtime ends it.
        let ends_game = pos.g.half > 2 || (pos.g.half == 2 && !draw_with_overtime(pos));
        if ends_game && pos.g.end_unheld {
            return false;
        }
        let mut s = 0;
        while s < SLOTS {
            let p = &pos.players[s];
            if p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
                return false;
            }
            for k in ONCE_PER_HALF_BY_FALLBACK {
                if pos.used[s].has(k) {
                    return false;
                }
            }
            s += 1;
        }
        true
    } else {
        // A golden goal pushes the EndGame sequence.
        !(pos.g.half == 3 && pos.g.options & opt::OVERTIME_GOLDEN_GOAL != 0 && pos.g.end_unheld)
    }
}

/// The unzap at the drive end is held (start lane, 12-26): no zapped player, or every zapped
/// player's original held by the table (`Raise::zap_slot`) and the table without the zaps
/// makeable (`Players::unzapped`).
fn unzap_is_held(pos: &Position) -> bool {
    // (step 3b) A Wisdom grant on a player with an entry: not held here (the drive end takes it
    // away first, [`drive_end_unzap_is_held`]).
    pos.players.wisdom().is_none_or(|w| !pos.players.has_zap_entry(w.slot)) && unzap_is_held_in(&pos.players, pos.g.zapped)
}

/// [`unzap_is_held`] of the players `players` with the zapped bits `zapped`.
fn unzap_is_held_in(players: &crate::players::Players, zapped: [u32; 2]) -> bool {
    // (m37 r13) Every zapped player either has an entry or is a frog for good (no entry left
    // after his second unzap); an entry may belong to a player who is no longer zapped (his own
    // player back after the first of two entries).
    // (m37 r18 step 3b) Every entry is the position's, its form put back by the unzap
    // (`Players::unzap_all`): held whatever the table.
    let entries = players.zap_bits();
    for t in 0..2 {
        let mut b = zapped[t] & !entries[t];
        while b != 0 {
            let i = b.trailing_zeros() as usize;
            b &= b - 1;
            if !is_frog(&players[t * TEAM_SLOTS + i]) {
                return false;
            }
        }
    }
    true
}

/// `getFaintingCount`'s unzap (bb2025 :592-599) at a drive end: every zapped player gets his
/// original player back (`Game::unzap_player`). Nothing it does reads or rolls dice, so it runs
/// before the knock-out recovery.
/// The number of players given back.
pub fn unzap_players(pos: &mut Position) -> u32 {
    // (m37 r13) The zapped flag is the restored original's (`Game::restore_original` puts the
    // list entry's player back, whose `zapped` is his own): a player's first entry is his own
    // player (not zapped), a frog zapped again took a second entry with the frog as its
    // original, which the next drive end puts back zapped (and with no entry left: a frog for
    // good). A frog without an entry keeps his bit.
    let (restored, frogs) = pos.players.unzap_all();
    for s in 0..SLOTS {
        if restored >> s & 1 != 0 {
            let (t, i) = (s / TEAM_SLOTS, s % TEAM_SLOTS);
            if frogs >> s & 1 != 0 {
                pos.g.zapped[t] |= 1 << i;
            } else {
                pos.g.zapped[t] &= !(1 << i);
            }
        }
    }
    restored.count_ones()
}

/// (m37 r13) Whether the player is a frog (`special_effect::zapped`: the frog's skills, ST 1,
/// AG 2, PA 0; a prayer's temporaries change neither).
pub(crate) fn is_frog(p: &crate::state::PlayerData) -> bool {
    use crate::enums::SkillId;
    use crate::state::stat;
    [SkillId::Dodge, SkillId::NoBall, SkillId::Titchy, SkillId::Stunty, SkillId::VeryLongLegs, SkillId::Leap].iter().all(|k| p.has_skill(*k))
        && p.stats[stat::ST] == 1
        && p.stats[stat::AG] == 2
        && p.stats[stat::PA] == 0
}

/// `UtilBox::put_player_into_box`: the first free row of the box column of the player's state.
pub(crate) fn put_player_into_box(pos: &mut Position, slot: Slot) {
    use crate::geom::*;
    use crate::pstate::{BADLY_HURT, BANNED, EXHAUSTED, KNOCKED_OUT, MISSING, RIP, SERIOUS_INJURY, SETUP_PREVENTED};
    let home = is_home_slot(slot);
    let Some(state) = pos.board.state(slot) else { return };
    let base = state.base();
    let (h, a) = if base == RESERVE || base == EXHAUSTED || base == SETUP_PREVENTED {
        (RSV_HOME_X, RSV_AWAY_X)
    } else if base == KNOCKED_OUT {
        (KO_HOME_X, KO_AWAY_X)
    } else if base == BADLY_HURT {
        (BH_HOME_X, BH_AWAY_X)
    } else if base == SERIOUS_INJURY {
        (SI_HOME_X, SI_AWAY_X)
    } else if base == RIP {
        (RIP_HOME_X, RIP_AWAY_X)
    } else if base == BANNED {
        (BAN_HOME_X, BAN_AWAY_X)
    } else if base == MISSING {
        (MNG_HOME_X, MNG_AWAY_X)
    } else {
        return;
    };
    let x = if home { h } else { a };
    pos.board.remove_coord(slot);
    let y = first_free_box_row(pos, x);
    debug_assert_eq!(y, first_free_box_row_walk(pos, x));
    pos.board.set_coord(slot, Coord::new(x, y));
}

/// The first row of box column `x` nobody is in: the rows taken, in one pass over the players
/// (a box square holds a player exactly when one has its coordinate; at most `SLOTS` rows are
/// taken, so a free one is among the first 64). The same row as the walk below
/// (`tests::the_first_free_box_row_is_the_walks`).
#[inline]
fn first_free_box_row(pos: &Position, x: i8) -> i8 {
    let mut taken = 0u64;
    let mut s = 0;
    while s < SLOTS {
        let c = pos.board.coord(s as Slot);
        if c.x == x && c.y >= 0 && c.y < 64 {
            taken |= 1 << c.y;
        }
        s += 1;
    }
    (!taken).trailing_zeros() as i8
}

/// [`first_free_box_row`] as `put_player_into_box` walked first: row by row, asking who is there.
#[allow(dead_code)]
fn first_free_box_row_walk(pos: &Position, x: i8) -> i8 {
    let mut y = 0;
    while pos.board.player_at(Coord::new(x, y)) != NO_SLOT {
        y += 1;
    }
    y
}

/// `recover_knockouts_and_fainting` at a drive end, without zapped players: per knocked-out
/// player (home team first) a d6, recovering on more than 1 and, with the team's bonus, more
/// than 3: RESERVE and boxed; EXHAUSTED and SETUP_PREVENTED players RESERVE; in sweltering
/// heat a d3, and per team that many random players on the pitch EXHAUSTED and boxed; then
/// `UtilBox::put_all_players_into_box`. The fainting count (0 without sweltering heat).
fn recover_knockouts_and_fainting<D: Dice>(ctx: &mut Ctx<D>) -> i32 {
    use crate::dice::RollKind;
    use crate::pstate::{EXHAUSTED, KNOCKED_OUT, SETUP_PREVENTED};
    let sweltering = ctx.pos.g.weather == crate::enums::Weather::SwelteringHeat;
    let mut fainting_count = 0;
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        let Some(state) = ctx.pos.board.state(slot) else { continue };
        let base = state.base();
        if base == KNOCKED_OUT {
            let bonus = ctx.pos.turn[!is_home_slot(slot) as usize].ko_recovery_bonus as i32;
            let roll = ctx.dice.d6(RollKind::Other);
            if D::RECORDS {
                let recovered = roll > 1 && roll + bonus > 3;
                ctx.dice.report(crate::report::Rep::TurnEndKo { slot, recovered, roll: roll as i8, bonus: bonus as i8, bugmans: 0 });
            }
            if roll > 1 && roll + bonus > 3 {
                ctx.pos.board.set_state(slot, state.change_base(RESERVE));
                put_player_into_box(&mut ctx.pos, slot);
            }
        }
        if base == EXHAUSTED || base == SETUP_PREVENTED {
            ctx.pos.board.set_state(slot, state.change_base(RESERVE));
        }
    }
    if sweltering {
        let fainting = ctx.dice.d3(RollKind::Other);
        fainting_count = fainting;
        for home in [true, false] {
            // The team's players on the pitch, in team order; a pick leaves the list.
            let mut on_pitch = [NO_SLOT; crate::board::TEAM_SLOTS];
            let mut n = 0;
            for t in super::kickoff::team_slots(home) {
                let c = ctx.pos.board.coord(t as Slot);
                if c.is_some() && !c.is_box() {
                    on_pitch[n] = t as Slot;
                    n += 1;
                }
            }
            let mut i = 0;
            while i < fainting && n > 0 {
                let at = ctx.dice.range(n as u32, RollKind::Other) as usize;
                let slot = on_pitch[at];
                on_pitch.copy_within(at + 1..n, at);
                n -= 1;
                if let Some(cur) = ctx.pos.board.state(slot) {
                    ctx.pos.board.set_state(slot, cur.change_base(EXHAUSTED));
                }
                put_player_into_box(&mut ctx.pos, slot);
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::TurnEndHeat { slot });
                }
                i += 1;
            }
        }
    }
    // `UtilBox::put_all_players_into_box`.
    let pos = &mut ctx.pos;
    pos.board.refresh_boxes();
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        if let Some(state) = pos.board.state(slot) {
            if state.can_be_set_up_next_drive() {
                pos.board.set_state(slot, state.change_base(RESERVE));
                put_player_into_box(pos, slot);
            }
        }
    }
    fainting_count
}

/// `StepEndTurn::remove_rerolls_lasting_for_drive`.
fn remove_rerolls_lasting_for_drive<D: Dice>(pos: &mut Position, dice: &mut D, home: bool, new_half: bool) {
    let half = pos.g.half;
    let t = &mut pos.turn[!home as usize];
    let sum = t.rerolls_brilliant_coaching_one_drive + t.rerolls_pump_up_the_crowd_one_drive + t.reroll_show_star_one_drive;
    if sum <= 0 {
        return;
    }
    // `ReportBrilliantCoachingReRollsLost(team, amount)`, then (F17.1)
    // `ReportPumpUpTheCrowdReRollsLost` and `ReportShowStarReRollsLost` (the reports follow the
    // changes, each source with re-rolls, in this order).
    if D::RECORDS {
        let team = !home as u8;
        if t.rerolls_brilliant_coaching_one_drive > 0 {
            dice.report(crate::report::Rep::BrilliantCoachingLost { team, amount: t.rerolls_brilliant_coaching_one_drive as i8 });
        }
        if t.rerolls_pump_up_the_crowd_one_drive > 0 {
            dice.report(crate::report::Rep::PumpUpTheCrowdLost { team, amount: t.rerolls_pump_up_the_crowd_one_drive as i8 });
        }
        if t.reroll_show_star_one_drive > 0 {
            dice.report(crate::report::Rep::ShowStarLost { team, amount: t.reroll_show_star_one_drive as i8 });
        }
    }
    t.rerolls_brilliant_coaching_one_drive = 0;
    t.rerolls_pump_up_the_crowd_one_drive = 0;
    t.reroll_show_star_one_drive = 0;
    if !new_half || half > 1 {
        t.rerolls = if t.rerolls > sum { t.rerolls - sum } else { 0 };
    }
}

/// `UtilServerGame::prepare_for_setup_team`: with eleven or more RESERVE players who are not
/// keen (`canJoinTeamIfLessThanEleven`), the keen RESERVE players are SETUP_PREVENTED.
pub fn prepare_for_setup(pos: &mut Position, home: bool) {
    let mut non_keen = 0;
    let mut keen = 0;
    for s in super::kickoff::team_slots(home) {
        if pos.board.state(s as Slot).is_some_and(|st| st.base() == RESERVE) {
            if pos.players[s].has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN) {
                keen += 1;
            } else {
                non_keen += 1;
            }
        }
    }
    if keen == 0 || non_keen < 11 {
        return;
    }
    for s in super::kickoff::team_slots(home) {
        if let Some(st) = pos.board.state(s as Slot) {
            if st.base() == RESERVE && pos.players[s].has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN) {
                pos.board.set_state(s as Slot, st.change_base(crate::pstate::SETUP_PREVENTED));
            }
        }
    }
}

/// bb2025 `StateMechanic::start_half` for half 2 and later (the apothecaries are set only for
/// half 1): the half, the turn counters, who plays, the ball off the pitch; up to half 2 the
/// re-rolls from the team sheet and the REROLL inducement, the leaders forgotten, the
/// ONCE_PER_HALF skills unused, and `reset_inducements`: the CONDITIONAL_REROLL inducement (the
/// Team Mascot) gets its use back (`set_uses(0)`; the bridge admits a mascot of one use only, so
/// "a use left" is `ind::MASCOT`); the ONCE_PER_DRIVE skills unused.
fn start_half(pos: &mut Position, half: i8) {
    pos.g.half = half;
    pos.turn[0].turn_nr = 0;
    pos.turn[1].turn_nr = 0;
    pos.g.home_playing = if pos.g.home_first_offense { half % 2 == 0 } else { half % 2 != 0 };
    pos.g.ball = Coord::NONE;
    pos.g.ball_in_play = false;
    if half <= 2 {
        for t in 0..2 {
            pos.turn[t].rerolls = pos.g.team_rerolls[t] + pos.g.extra_rerolls[t];
            pos.turn[t].leader_state = crate::enums::LeaderState::None;
            if pos.turn[t].inducements & ind::CONDITIONAL_REROLL != 0 {
                pos.turn[t].inducements |= ind::MASCOT;
            }
        }
        pos.g.leaders = [0; 2];
        reset_used(pos, &ONCE_PER_HALF_SKILLS);
    }
    reset_used(pos, &ONCE_PER_DRIVE_SKILLS);
}

/// The START_GAME branch of bb2025 `StepInitKickoff`: `StateMechanic::start_half(1)` (with
/// `add_apothecaries` of the first half), no chef rolls (`roll_for_chef_at_start_of_half` is
/// false for BB2025), SETUP mode, `Game::start_turn`, `prepare_for_setup` for both teams.
/// False, with nothing changed, when the start of a half reaches state that is not held: a used
/// skill whose usage type the generated table may not list, the partner enhancement (as
/// `drive_end_is_held` at a new half).
pub fn start_game(pos: &mut Position) -> bool {
    let mut s = 0;
    while s < SLOTS {
        let p = &pos.players[s];
        if p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
            return false;
        }
        for k in ONCE_PER_HALF_BY_FALLBACK {
            if pos.used[s].has(k) {
                return false;
            }
        }
        s += 1;
    }
    // `add_apothecaries` (home, away) comes before the re-rolls; they touch different fields.
    for t in 0..2 {
        pos.turn[t].apothecaries = pos.g.team_apothecaries[t];
        let wandering = pos.g.extra_apothecaries[t];
        if wandering > 0 {
            pos.turn[t].apothecaries += wandering;
            pos.turn[t].wandering_apothecaries = wandering;
        }
        let doctors = pos.g.extra_plague_doctors[t];
        if doctors > 0 {
            pos.turn[t].plague_doctors = doctors;
        }
    }
    start_half(pos, 1);
    set_turn_mode(pos, TurnMode::Setup);
    start_turn(pos);
    prepare_for_setup(pos, true);
    prepare_for_setup(pos, false);
    true
}

/// `set_parameter`: the engine step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, SkillId, StepId};
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_USED_PRO, KNOCKED_OUT};
    use crate::rules::Action;
    use crate::state::{MoveSq, PlayerData};
    use crate::steps::{end_inducement, forgone_stalling, init_inducement, pick_me_up};

    /// `first_free_box_row` against the walk it replaced, for every box column of random
    /// positions: players in the boxes (few columns and low rows, so that rows fill up and
    /// leave gaps), on the pitch and nowhere; and `put_player_into_box` puts the same player
    /// on the same square either way.
    #[test]
    fn the_first_free_box_row_is_the_walks() {
        use crate::geom::*;
        use crate::pstate::{BADLY_HURT, RESERVE};
        const COLUMNS: [i8; 14] = [
            RSV_HOME_X, RSV_AWAY_X, KO_HOME_X, KO_AWAY_X, BH_HOME_X, BH_AWAY_X, SI_HOME_X, SI_AWAY_X, RIP_HOME_X, RIP_AWAY_X, BAN_HOME_X, BAN_AWAY_X,
            MNG_HOME_X, MNG_AWAY_X,
        ];
        let mut r = crate::moves::tests::Rng(0xB0C5_0F7E_D06E_0075);
        let (mut asked, mut gaps, mut deep, mut put) = (0u32, 0u32, 0u32, 0u32);
        for i in 0..20_000u32 {
            let mut pos = Position::blank();
            let columns = 1 + r.below(4) as usize;
            let rows = 1 + r.below(34);
            for slot in 0..SLOTS as Slot {
                match r.below(8) {
                    0 => {}
                    1 => pos.board.set_coord(slot, Coord::new(r.below(26) as i8, r.below(15) as i8)),
                    _ => pos.board.set_coord(slot, Coord::new(COLUMNS[r.below(columns as u64) as usize], r.below(rows) as i8)),
                }
                pos.board.set_state(slot, PState([RESERVE, KNOCKED_OUT, BADLY_HURT, STANDING][r.below(4) as usize]));
            }
            for x in COLUMNS {
                let y = first_free_box_row(&pos, x);
                assert_eq!(y, first_free_box_row_walk(&pos, x), "case {i} column {x}");
                asked += 1;
                gaps += (0..SLOTS as Slot).any(|s| pos.board.coord(s).x == x && pos.board.coord(s).y > y) as u32;
                deep += (y > 8) as u32;
            }
            // The whole helper, on a copy, against its walk written out.
            let slot = r.below(SLOTS as u64) as Slot;
            let mut boxed = pos;
            put_player_into_box(&mut boxed, slot);
            let at = boxed.board.coord(slot);
            // (A standing player has no box and stays where he is.)
            if pos.board.state(slot).is_some_and(|s| s.base() != STANDING) {
                let mut walked = pos;
                walked.board.remove_coord(slot);
                assert!(COLUMNS.contains(&at.x), "case {i}: not boxed");
                assert_eq!(at.y, first_free_box_row_walk(&walked, at.x), "case {i}: the player's row");
                put += 1;
            } else {
                assert_eq!(at, pos.board.coord(slot), "case {i}: moved");
            }
        }
        println!("BOXROW columns asked {asked}, with a gap below a player {gaps}, first free row past 8: {deep}; players boxed {put}");
        assert!(asked > 200_000 && gaps > 20_000 && deep > 1_000 && put > 10_000, "{asked} {gaps} {deep} {put}");
    }

    /// `start_game_mode_transitions_to_setup_and_calls_start_half`,
    /// `start_half_apothecaries_set_at_half_1`, `add_apothecaries_adds_wandering_from_inducement_set`,
    /// `add_apothecaries_adds_plague_doctors`.
    #[test]
    fn the_start_of_the_game_starts_the_first_half() {
        let mut pos = Position::blank();
        pos.g.turn_mode = TurnMode::StartGame;
        pos.g.team_rerolls = [2, 1];
        pos.g.team_apothecaries = [1, 0];
        pos.g.extra_apothecaries = [1, 0];
        pos.g.extra_plague_doctors = [0, 2];
        pos.g.home_first_offense = true;
        assert!(start_game(&mut pos));
        assert_eq!(pos.g.half, 1);
        assert_eq!(pos.g.turn_mode, TurnMode::Setup);
        assert!(!pos.g.home_playing);
        assert_eq!((pos.turn[0].rerolls, pos.turn[1].rerolls), (2, 1));
        assert_eq!((pos.turn[0].apothecaries, pos.turn[0].wandering_apothecaries), (2, 1));
        assert_eq!((pos.turn[1].apothecaries, pos.turn[1].plague_doctors), (0, 2));
        // state_mechanic.rs `reset_inducements_resets_conditional_reroll_uses`: the mascot's
        // use comes back at the start of the half.
        let mut pos = Position::blank();
        pos.turn[1].inducements |= ind::CONDITIONAL_REROLL;
        assert!(start_game(&mut pos));
        assert_eq!(pos.turn[1].inducements & ind::MASCOT, ind::MASCOT);
        assert_eq!(pos.turn[0].inducements & ind::MASCOT, 0);
    }

    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.turn[0].turn_nr = 3;
        pos.turn[1].turn_nr = 2;
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn place(pos: &mut Position, slot: Slot, x: i8, y: i8, state: u32) {
        pos.board.set_coord(slot, Coord::new(x, y));
        pos.board.set_state(slot, PState(state));
    }

    fn run(ctx: &mut Ctx<SeededDice>) -> (Flow, Entry, Box<Fx>) {
        let mut e = Entry::new(StepId::EndTurn);
        let mut fx = Box::new(Fx::new());
        let flow = start(ctx, &mut e, &mut fx);
        (flow, e, fx)
    }

    /// The group's steps as the machine calls them; any other kind waits.
    struct G;
    impl Steps for G {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;
        fn ported(_step: StepId) -> bool {
            true
        }
        fn start(ctx: &mut Ctx<SeededDice>, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::EndTurn => start(ctx, e, fx),
                StepId::ForgoneStalling => forgone_stalling::start(ctx, e, fx),
                StepId::InitInducement => init_inducement::start(ctx, e, fx),
                StepId::EndInducement => end_inducement::start(ctx, e, fx),
                StepId::PickMeUp => pick_me_up::start(ctx, e, fx),
                _ => Flow::Continue,
            }
        }
        fn command(_ctx: &mut Ctx<SeededDice>, _e: &mut Entry, _a: &Action, _fx: &mut Fx) -> Flow {
            Flow::Unported
        }
        fn set_param(_ctx: &mut Ctx<SeededDice>, e: &mut Entry, p: &Param) -> Recv {
            match e.step {
                StepId::EndTurn => set_param(e, p),
                StepId::ForgoneStalling => forgone_stalling::set_param(e, p),
                StepId::InitInducement => init_inducement::set_param(e, p),
                StepId::EndInducement => end_inducement::set_param(e, p),
                StepId::PickMeUp => pick_me_up::set_param(e, p),
                _ => Recv::Pass,
            }
        }
        fn on_push(_ctx: &mut Ctx<SeededDice>, _seq: &[Entry]) {}
        fn finished(_ctx: &Ctx<SeededDice>) -> bool {
            false
        }
    }

    /// step_end_turn.rs `execute_step`, the REGULAR arm without a new half: the other team
    /// plays, its turn number goes up, its turn has not started; `start_turn` clears the
    /// per-turn flags of both teams, the acting player, thrower and defender; the
    /// START_OF_OWN_TURN Inducement sequence for the team now playing is pushed.
    #[test]
    fn a_regular_turn_change_hands_over_and_pushes_the_inducement_sequence() {
        let mut c = ctx();
        let pos = &mut c.pos;
        pos.g.stalling = true;
        pos.g.home_additional_assists = 1;
        pos.g.away_additional_assists = 1;
        pos.g.timeout_enforced = true;
        pos.g.defender = 40;
        pos.g.defender_action = Some(PlayerAction::Block);
        pos.g.last_defender = 40;
        pos.g.pass_coordinate = Coord::new(4, 4);
        pos.acting.slot = 2;
        pos.acting.action = Some(PlayerAction::Move);
        pos.turn[0].set_flag(td::BLITZ_USED | td::REROLL_USED | td::TURN_STARTED | td::COACH_BANNED, true);
        pos.turn[0].mark_acted(2);
        pos.turn[1].set_flag(td::TURN_STARTED | td::FIRST_TURN_AFTER_KICKOFF | td::FOUL_USED, true);
        pos.move_squares.add(MoveSq { c: Coord::new(3, 3), dodge: 0, gfi: 0 });
        let (flow, e, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        // (A step that ends writes only what it captured at its start.)
        let s = state_of(&e);
        assert_eq!((s.turn_nr, s.half), (3, 1));
        let pos = &c.pos;
        assert!(!pos.g.home_playing);
        assert_eq!(pos.g.turn_mode, TurnMode::Regular);
        assert_eq!((pos.turn[0].turn_nr, pos.turn[1].turn_nr), (3, 3));
        // The team that played keeps `turn_started`; only the per-turn flags go.
        assert_eq!(pos.turn[0].flags, td::TURN_STARTED | td::COACH_BANNED);
        assert_eq!(pos.turn[0].acted, 0);
        assert_eq!(pos.turn[1].flags, 0);
        assert!(!pos.g.stalling && !pos.g.timeout_enforced && pos.g.concession_possible);
        assert_eq!((pos.g.home_additional_assists, pos.g.away_additional_assists), (0, 1));
        assert_eq!((pos.g.defender, pos.g.defender_action, pos.g.last_defender), (NO_SLOT, None, NO_SLOT));
        assert!(pos.g.pass_coordinate.is_none());
        assert_eq!(pos.acting, Acting::NONE);
        assert!(pos.move_squares.as_slice().is_empty());
        let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
        assert_eq!(
            ids,
            [StepId::InitInducement, StepId::Apothecary, StepId::Apothecary, StepId::CatchScatterThrowIn, StepId::EndInducement]
        );
    }

    /// The additional assist is kept before the team's first turn (`turn_nr >= 1`).
    #[test]
    fn the_additional_assist_stays_before_the_first_turn() {
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 0;
        c.pos.g.home_additional_assists = 1;
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.home_additional_assists, 1);
    }

    /// engine: step_end_turn.rs::additional_assist_cleared_at_real_turn_end_even_without_turn_started
    #[test]
    fn the_additional_assist_is_cleared_without_a_started_turn() {
        let mut c = ctx();
        c.pos.g.home_playing = true;
        c.pos.turn[0].turn_nr = 1;
        c.pos.turn[0].set_flag(td::TURN_STARTED, false);
        c.pos.g.home_additional_assists = 1;
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.home_additional_assists, 0);
    }

    /// engine: step_end_turn.rs::dodgy_snack_enhancement_cleared_at_end_of_drive
    #[test]
    fn the_dodgy_snack_is_cleared_at_the_end_of_the_drive() {
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        place(&mut c.pos, 3, 5, 5, STANDING);
        c.pos.players[3].stats[crate::state::stat::AV] = 9;
        c.pos.players[3].stats[crate::state::stat::MA] = 6;
        assert!(c.pos.g.overlay.add(3, crate::state::ov::SNACK, 0));
        assert_eq!((c.pos.av(3), c.pos.ma(3)), (8, 5));
        assert_eq!(run(&mut c).0, Flow::Next);
        assert!(!c.pos.g.overlay.has(3, crate::state::ov::SNACK));
        assert_eq!((c.pos.av(3), c.pos.ma(3)), (9, 6));
    }

    /// engine: step_end_turn.rs::touchdown_on_the_last_turn_of_the_game_keeps_once_per_drive_marks
    #[test]
    fn a_touchdown_that_ends_the_game_keeps_the_once_per_drive_marks() {
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        touchdown(&mut c);
        place(&mut c.pos, 6, 5, 5, STANDING);
        c.pos.used[6].insert(SkillId::BeerBarrelBash);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.score, [1, 0]);
        assert!(c.pos.used[6].has(SkillId::BeerBarrelBash));
    }

    /// A touchdown on turn 8 of the first half ends the half, not the game: the second half
    /// starts with its kick-off, no END_GAME. The half-2 cases are in
    /// `a_touchdown_that_ends_the_game_keeps_the_once_per_drive_marks` and
    /// `the_unported_branches_report_themselves`.
    /// engine: step_end_turn.rs::a_half_one_turn_eight_touchdown_is_not_the_end_of_the_game
    #[test]
    fn a_half_one_turn_eight_touchdown_starts_the_second_half() {
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        touchdown(&mut c);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.score, [1, 0]);
        assert_eq!((c.pos.g.half, c.pos.g.turn_mode), (2, TurnMode::Setup));
        let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
        assert_eq!(ids[0], StepId::InitKickoff);
        assert!(!ids.contains(&StepId::EndGame));
    }

    /// util_player.rs `refresh_players_for_turn_start`: the transitions per base, the stunned
    /// player of the team now playing, the used-Pro bit, the once-per-turn skills.
    #[test]
    fn players_are_refreshed_for_the_turn_start() {
        let mut c = ctx();
        let pos = &mut c.pos;
        place(pos, 0, 1, 1, MOVING);
        place(pos, 1, 2, 1, PRONE | BIT_USED_PRO);
        place(pos, 2, 3, 1, STUNNED | BIT_ACTIVE);
        place(pos, 3, 4, 1, BLOCKED | BIT_ACTIVE);
        place(pos, 4, crate::geom::RSV_HOME_X, 0, KNOCKED_OUT | BIT_USED_PRO);
        place(pos, 32, 10, 1, STUNNED | BIT_ACTIVE);
        place(pos, 33, 11, 1, STANDING);
        place(pos, 34, 12, 1, FALLING);
        place(pos, 35, 13, 1, HIT_ON_GROUND);
        let mut used = crate::state::UsedSet::EMPTY;
        used.insert(SkillId::Dodge);
        used.insert(SkillId::Swoop);
        used.insert(SkillId::Leader);
        pos.used[33] = used;
        assert_eq!(run(&mut c).0, Flow::Next);
        let st = |s: Slot| c.pos.board.state(s).unwrap().0;
        assert_eq!(st(0), STANDING | BIT_ACTIVE);
        assert_eq!(st(1), PRONE | BIT_ACTIVE);
        // Home is not the team now playing: its stunned player stays.
        assert_eq!(st(2), STUNNED | BIT_ACTIVE);
        assert_eq!(st(3), STANDING | BIT_ACTIVE);
        assert_eq!(st(4), KNOCKED_OUT);
        assert_eq!(st(32), PRONE);
        assert_eq!(st(33), STANDING | BIT_ACTIVE);
        assert_eq!(st(34), STANDING | BIT_ACTIVE);
        assert_eq!(st(35), STANDING | BIT_ACTIVE);
        let mut left = crate::state::UsedSet::EMPTY;
        left.insert(SkillId::Leader);
        assert_eq!(c.pos.used[33], left);
    }

    /// skill_id.rs `usage_type`: ONCE_PER_TURN is Dodge, Pro, Lone Fouler, Sure Feet and
    /// Whirling Dervish, ONCE_PER_TURN_BY_TEAM_MATE is Swoop.
    #[test]
    fn the_per_turn_skills_are_the_engines() {
        let mut want = SkillSet::EMPTY;
        for s in [SkillId::Dodge, SkillId::Pro, SkillId::LoneFouler, SkillId::SureFeet, SkillId::WhirlingDervish, SkillId::Swoop] {
            want.insert(s);
        }
        assert_eq!(PER_TURN_SKILLS, want);
    }

    /// step_end_turn.rs: the skipped turn modes publish END_TURN and change nothing.
    #[test]
    fn a_skipped_turn_mode_only_publishes_end_turn() {
        for mode in [TurnMode::Blitz, TurnMode::KickoffReturn, TurnMode::PassBlock, TurnMode::IllegalSubstitution, TurnMode::Swarming, TurnMode::DumpOffPassBlock] {
            let mut c = ctx();
            c.pos.g.turn_mode = mode;
            c.pos.g.stalling = true;
            let mut m: Machine<Action> = Machine::new();
            // END_INDUCEMENT stores and consumes END_TURN.
            assert!(m.stack.push_sequence(&[Entry::new(StepId::EndTurn), Entry::new(StepId::NoOp), Entry::new(StepId::EndInducement)]));
            let mut fx = Box::new(Fx::new());
            assert_eq!(m.run::<G>(&mut c, &mut fx), Halt::Decision);
            assert_eq!(m.stack.entries()[0].p[end_inducement::END_TURN], 1);
            assert!(c.pos.g.home_playing && c.pos.g.stalling);
            assert_eq!(c.pos.turn[1].turn_nr, 2);
        }
    }

    /// step_end_turn.rs KICKOFF arm: the hand-over to the receiving team's first turn.
    #[test]
    fn a_kickoff_hand_over_starts_the_first_turn_after_the_kickoff() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        c.pos.g.stalling = true;
        c.pos.turn[1].set_flag(td::TURN_STARTED, true);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        let pos = &c.pos;
        assert!(!pos.g.home_playing);
        assert_eq!((pos.g.turn_mode, pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
        assert_eq!(pos.turn[1].turn_nr, 3);
        assert_eq!(pos.turn[1].flags, td::FIRST_TURN_AFTER_KICKOFF);
        // The stalling flag is reset in REGULAR only.
        assert!(pos.g.stalling);
        assert_eq!(fx.pushed()[0].step, StepId::InitInducement);
    }

    fn touchdown(c: &mut Ctx<SeededDice>) {
        place(&mut c.pos, 5, FIELD_WIDTH - 1, 7, STANDING | BIT_ACTIVE);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
    }

    /// step_end_turn.rs `star_of_the_show_is_offered_on_a_touchdown_and_grants_a_drive_reroll`,
    /// `star_of_the_show_is_granted_after_the_new_half_starts` (12-26): the touchdown by a player
    /// with the skill unused asks (the step waits, nothing changed); another command asks again;
    /// an accepted skill is marked used and the team whose turn ended gets the one-drive re-roll
    /// (after the drive's re-rolls went, or after the new half reset them); a declined one gives
    /// none.
    #[test]
    fn star_of_the_show_asks_at_a_touchdown_and_grants_a_drive_re_roll() {
        for (accept, last_turn) in [(true, false), (false, false), (true, true)] {
            let mut c = ctx();
            touchdown(&mut c);
            let mut props = PropSet::EMPTY;
            let p = prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN;
            props.0[(p.0 >> 6) as usize] |= 1 << (p.0 & 63);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::StarOfTheShow);
            c.pos.players[5] = PlayerData::new([6, 3, 3, 4, 8], skills, props);
            c.pos.turn[0].rerolls = 2;
            if last_turn {
                (c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr) = (8, 8);
            }
            let (flow, mut e, mut fx) = run(&mut c);
            assert_eq!(flow, Flow::Continue);
            assert_eq!((c.pos.g.score, c.pos.g.turn_mode, c.pos.g.ball_in_play), ([0, 0], TurnMode::Regular, true));
            let s = state_of(&e);
            assert_eq!((s.touchdown, s.star, s.next_sequence_pushed), (Some(true), None, false));
            assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Continue);
            let a = Action::new(act::USE_SKILL, accept as i16, SkillId::StarOfTheShow as i16);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert_eq!(c.pos.used[5].has(SkillId::StarOfTheShow), accept);
            let t = &c.pos.turn[0];
            let base = if last_turn { 0 } else { 2 };
            assert_eq!((t.rerolls, t.reroll_show_star_one_drive), (base + accept as i8, accept as i8), "{accept} {last_turn}");
        }
    }

    /// step_end_turn.rs `check_touchdown` and pick-me-up's `touchdown_condition_skips_pick_me_up`.
    #[test]
    fn a_touchdown_needs_a_standing_carrier_in_the_far_end_zone() {
        let mut c = ctx();
        touchdown(&mut c);
        assert!(check_touchdown(&c.pos, false) && check_touchdown(&c.pos, true));
        c.pos.g.ball_moving = true;
        assert!(!check_touchdown(&c.pos, false));
        c.pos.g.ball_moving = false;
        c.pos.board.set_state(5, PState(PRONE));
        assert!(!check_touchdown(&c.pos, false));
        // An away carrier scores in the other end zone.
        let mut c = ctx();
        place(&mut c.pos, 40, FIELD_WIDTH - 1, 7, STANDING);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
        assert!(!check_touchdown(&c.pos, false));
        place(&mut c.pos, 40, 0, 7, STANDING);
        c.pos.g.ball = Coord::new(0, 7);
        assert!(check_touchdown(&c.pos, false));
    }

    /// step_end_turn.rs `touchdown_increments_home_score`, `touchdown_sets_turn_mode_setup`,
    /// `touchdown_clears_the_ball`, `once_per_drive_marks_reset_at_a_touchdown_drive_end`,
    /// `knocked_out_players_roll_for_recovery`, `players_go_back_to_the_reserves`,
    /// `one_drive_rerolls_are_removed`, and the kick-off pushed by `push_next_sequence`.
    #[test]
    fn a_touchdown_ends_the_drive() {
        for seed in 0..12 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            touchdown(&mut c);
            let pos = &mut c.pos;
            place(pos, 6, 10, 7, PRONE);
            place(pos, 40, 12, 7, STANDING | BIT_ACTIVE);
            place(pos, 41, crate::geom::KO_AWAY_X, 0, KNOCKED_OUT);
            place(pos, 42, crate::geom::RSV_AWAY_X, 0, RESERVE | BIT_ACTIVE);
            place(pos, 43, crate::geom::BH_AWAY_X, 0, crate::pstate::BADLY_HURT);
            pos.used[6].insert(SkillId::BeerBarrelBash);
            pos.used[6].insert(SkillId::Leader);
            pos.turn[0].rerolls = 3;
            pos.turn[0].rerolls_brilliant_coaching_one_drive = 1;
            pos.turn[1].rerolls = 2;
            let roll = SeededDice::new(seed).d6(crate::dice::RollKind::Other);
            let (flow, _, fx) = run(&mut c);
            assert_eq!(flow, Flow::Next);
            let pos = &c.pos;
            assert_eq!(pos.g.score, [1, 0]);
            assert!(pos.g.home_playing && !pos.g.setup_offense);
            assert_eq!((pos.g.turn_mode, pos.g.half), (TurnMode::Setup, 1));
            assert_eq!((pos.turn[0].turn_nr, pos.turn[1].turn_nr), (3, 2));
            assert!(pos.g.ball.is_none() && !pos.g.ball_in_play);
            assert_eq!((pos.turn[0].rerolls, pos.turn[0].rerolls_brilliant_coaching_one_drive, pos.turn[1].rerolls), (2, 0, 2));
            assert!(!pos.used[6].has(SkillId::BeerBarrelBash) && pos.used[6].has(SkillId::Leader));
            assert_eq!(c.dice.calls, 1);
            for s in [5, 6, 40, 42] {
                let home = s < 32;
                assert_eq!(pos.board.state(s).unwrap().base(), RESERVE, "{s}");
                assert_eq!(pos.board.coord(s).x, if home { crate::geom::RSV_HOME_X } else { crate::geom::RSV_AWAY_X });
            }
            let recovered = roll > 3;
            assert_eq!(pos.board.state(41).unwrap().base(), if recovered { RESERVE } else { KNOCKED_OUT });
            assert_eq!(pos.board.coord(41).x, if recovered { crate::geom::RSV_AWAY_X } else { crate::geom::KO_AWAY_X });
            assert_eq!(pos.board.state(43).unwrap().base(), crate::pstate::BADLY_HURT);
            // The reserve box has one player a row.
            let mut rows: Vec<i8> = [40, 41, 42].iter().filter(|s| pos.board.coord(**s).x == crate::geom::RSV_AWAY_X).map(|s| pos.board.coord(*s).y).collect();
            rows.sort();
            assert_eq!(rows, (0..rows.len() as i8).collect::<Vec<_>>());
            let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
            assert_eq!((ids[0], ids[1], ids.len()), (StepId::InitKickoff, StepId::Setup, 20));
        }
    }

    /// step_end_turn.rs: an off-turn touchdown gives the scorer's team the play and a turn;
    /// the bonus of the keg lets a 2 recover.
    #[test]
    fn an_off_turn_touchdown_counts_a_turn_for_the_scorer() {
        let mut c = ctx();
        place(&mut c.pos, 40, 0, 7, STANDING);
        c.pos.g.ball = Coord::new(0, 7);
        c.pos.g.ball_in_play = true;
        let (flow, _, _) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.score, [0, 1]);
        assert!(!c.pos.g.home_playing);
        assert_eq!((c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr), (3, 3));
    }

    /// step_end_turn.rs `new_half_starts_the_second_half`, state_mechanic.rs
    /// `start_half_sets_half_counter`, `start_half_resets_turn_numbers`, `start_half_resets_
    /// rerolls_from_the_team`, `start_half_clears_leader_state`, the ONCE_PER_HALF reset.
    #[test]
    fn the_end_of_the_first_half_starts_the_second() {
        let mut c = ctx();
        let pos = &mut c.pos;
        pos.turn[0].turn_nr = 8;
        pos.turn[1].turn_nr = 8;
        pos.g.home_first_offense = true;
        pos.g.home_playing = false;
        pos.g.team_rerolls = [3, 2];
        pos.g.extra_rerolls = [0, 1];
        pos.turn[0].rerolls = 0;
        pos.turn[0].leader_state = crate::enums::LeaderState::Used;
        pos.g.leaders = [1, 0];
        pos.g.ball = Coord::new(5, 5);
        pos.g.ball_in_play = true;
        place(pos, 3, 5, 5, STANDING | BIT_ACTIVE);
        pos.used[3].insert(SkillId::Leader);
        pos.used[3].insert(SkillId::RaidingParty);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        let pos = &c.pos;
        assert_eq!((pos.g.half, pos.turn[0].turn_nr, pos.turn[1].turn_nr), (2, 0, 0));
        assert!(pos.g.home_playing, "the team that kicked first receives");
        assert_eq!(pos.g.turn_mode, TurnMode::Setup);
        assert_eq!((pos.turn[0].rerolls, pos.turn[1].rerolls), (3, 3));
        assert_eq!(pos.turn[0].leader_state, crate::enums::LeaderState::None);
        assert_eq!(pos.g.leaders, [0, 0]);
        assert!(pos.g.ball.is_none() && !pos.g.ball_in_play);
        assert!(pos.used[3].is_empty());
        assert_eq!(pos.board.state(3).unwrap().base(), RESERVE);
        assert_eq!(fx.pushed()[0].step, StepId::InitKickoff);
        assert_eq!(c.dice.calls, 0);
    }

    /// step_end_turn.rs `push_next_sequence` (Java bb2025/StepEndTurn:370-400, :511-522) and
    /// state_mechanic.rs `start_half_does_not_reset_leader_at_half_3`,
    /// `reset_inducements_skips_at_half_3`: half 2 drawn with overtime pushes the kick-off with
    /// its coin toss and starts half 3 without new re-rolls; the end of overtime ends the game;
    /// a touchdown in overtime is a kick-off, or with OVERTIME_GOLDEN_GOAL the EndGame sequence.
    #[test]
    fn overtime_starts_at_a_draw_and_ends_the_game() {
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.options |= opt::OVERTIME;
        c.pos.g.home_first_offense = true;
        c.pos.g.team_rerolls = [3, 2];
        c.pos.turn[0].rerolls = 1;
        c.pos.turn[0].leader_state = crate::enums::LeaderState::Used;
        c.pos.turn[1].inducements = ind::CONDITIONAL_REROLL;
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        let pos = &c.pos;
        assert_eq!((pos.g.half, pos.turn[0].turn_nr, pos.turn[1].turn_nr), (3, 0, 0));
        assert!(!pos.g.home_playing, "half 3 is odd: the first offence's opponent kicks");
        assert_eq!(pos.g.turn_mode, TurnMode::Setup);
        assert_eq!(pos.turn[0].rerolls, 1);
        assert_eq!(pos.turn[0].leader_state, crate::enums::LeaderState::Used);
        assert_eq!(pos.turn[1].inducements, ind::CONDITIONAL_REROLL);
        let steps: Vec<StepId> = fx.pushed().iter().map(|p| p.step).collect();
        assert_eq!(&steps[..3], &[StepId::CoinChoice, StepId::ReceiveChoice, StepId::InitKickoff]);
        // The end of overtime, drawn or not: the game ends, no half starts.
        for score in [[0, 0], [1, 0]] {
            let mut c = ctx();
            c.pos.g.half = 3;
            c.pos.turn[0].turn_nr = 8;
            c.pos.turn[1].turn_nr = 8;
            c.pos.g.options |= opt::OVERTIME;
            c.pos.g.score = score;
            let (flow, _, fx) = run(&mut c);
            assert_eq!(flow, Flow::Next);
            assert_eq!((c.pos.g.half, c.pos.turn[0].turn_nr), (3, 8));
            assert_eq!(fx.pushed()[0].step, StepId::InitEndGame);
        }
        // A touchdown in overtime.
        for golden in [false, true] {
            let mut c = ctx();
            touchdown(&mut c);
            c.pos.g.half = 3;
            c.pos.g.options |= opt::OVERTIME;
            if golden {
                c.pos.g.options |= opt::OVERTIME_GOLDEN_GOAL;
            }
            let (flow, _, fx) = run(&mut c);
            assert_eq!(flow, Flow::Next);
            assert_eq!(c.pos.g.score, [1, 0]);
            assert!(c.pos.g.ball.is_none() && !c.pos.g.ball_in_play);
            let first = if golden { StepId::InitEndGame } else { StepId::InitKickoff };
            assert_eq!(fx.pushed()[0].step, first);
        }
    }

    /// `a_zapped_player_gets_his_original_player_back_at_the_half_end` (and at a touchdown):
    /// the frog's slot holds the original player again, the zapped bits are cleared, the
    /// original is marked plain again; a fork that was not zapped ends its drive untouched.
    #[test]
    fn a_zapped_player_gets_his_original_player_back_at_the_drive_end() {
        use crate::steps::special_effect::zapped;
        let mut c = ctx();
        touchdown(&mut c);
        let mut r = *c.pos.players.raise();
        r.zap_plain = !0;
        c.pos.players.set_raise(r);
        let other = c.pos;
        let frog = 43;
        let orig = c.pos.players[frog];
        assert!(c.pos.players.zap(frog as Slot));
        assert_eq!(c.pos.players[frog], zapped(&orig));
        c.pos.g.zapped[1] = 1 << (frog - TEAM_SLOTS);
        let m = crate::machine::Machine::<crate::rules::Action>::new();
        assert_ne!(crate::state_hash::state_hash(&c.pos, &m, &Path::EMPTY), crate::state_hash::state_hash(&other, &m, &Path::EMPTY));
        let mut d = Ctx { pos: other, dice: SeededDice::new(1), path: Path::EMPTY };
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.players[frog], orig);
        assert_eq!(c.pos.g.zapped, [0; 2]);
        assert_eq!(c.pos.players.zap_held(), 0);
        assert_eq!(c.pos.players.raise().zap_plain >> frog & 1, 1);
        // The fork that was not zapped: the same drive end, its players as they were.
        assert_eq!(run(&mut d).0, Flow::Next);
        assert_eq!(d.pos.players[frog], orig);
        assert_eq!(*d.pos.players.raise(), *c.pos.players.raise());
    }

    /// m37 round 10: the zap and the drive end's unzap in a table a raise led to (the raised
    /// player is part of the remade table and his team has nothing more to raise, as the
    /// engine's game reads after a raise) and in one with a tracked skill enhancement whose
    /// player is not the frog (the grant is taken again in the remade table).
    #[test]
    fn a_raised_or_granted_table_is_zapped_and_unzapped() {
        use crate::players::Grant;
        use crate::steps::special_effect::zapped;
        let frog = 3usize;
        let raised = TEAM_SLOTS + 15;
        for granted in [false, true] {
            let mut c = ctx();
            touchdown(&mut c);
            let cand = c.pos.players[frog + 1];
            let mut r = *c.pos.players.raise();
            r.zap_plain = !0;
            r.held[1] = true;
            r.n[1] = 1;
            r.slot[1] = raised as Slot;
            r.cands[1][0] = cand;
            c.pos.players.set_raise(r);
            assert!(c.pos.players.add(1, 0));
            assert_eq!(c.pos.players.cell(), [0, 1]);
            let holder = frog + 2;
            // (step 3b) The zap reads the raise cell and makes a form; no tracked grant is held
            // at a zap (special_effect `zap_player`), one made after it keeps the forms.
            let orig = c.pos.players[frog];
            assert!(c.pos.players.zap(frog as Slot));
            assert_eq!(c.pos.players[frog], zapped(&orig));
            if granted {
                let base = c.pos.players[holder];
                c.pos.players.set_grant(Grant { slot: holder as Slot, skill: SkillId::FrenziedRush }, base);
            }
            assert_eq!(c.pos.players.cell(), [0, 1]);
            assert_eq!(c.pos.players.grant().is_some(), granted);
            assert_eq!(c.pos.players[raised], cand);
            c.pos.g.zapped[0] = 1 << frog;
            assert!(unzap_is_held(&c.pos));
            unzap_players(&mut c.pos);
            assert_eq!((c.pos.players[frog], c.pos.players[raised], c.pos.g.zapped), (orig, cand, [0; 2]));
            assert_eq!(c.pos.players.grant().is_some(), granted);
        }
    }

    /// (m37 r13, r14) A frog zapped again, entered with both entries: the first drive end gives
    /// his own player back, the second puts the frog back for good, zapped, with the frog's jump
    /// order (`Raise::zap_jump`).
    #[test]
    fn a_drive_end_that_makes_a_frog_for_good_is_held() {
        use crate::players::jump;
        use crate::steps::special_effect::zapped;
        let frog = 3usize;
        let mut c = ctx();
        touchdown(&mut c);
        let mut r = *c.pos.players.raise();
        r.zap_plain = !0;
        c.pos.players.set_raise(r);
        let orig = c.pos.players[frog];
        let toad = zapped(&orig);
        assert!(c.pos.players.zap(frog as Slot));
        assert!(c.pos.players.zap(frog as Slot));
        assert_eq!(c.pos.players[frog], toad);
        c.pos.g.zapped[0] = 1 << frog;
        assert!(unzap_is_held(&c.pos));
        unzap_players(&mut c.pos);
        assert_eq!((c.pos.players[frog], c.pos.g.zapped), (orig, [0; 2]));
        assert!(c.pos.players.has_zap_entry(frog as Slot));
        assert_eq!(c.pos.players.jump(frog as Slot), 0);
        assert!(unzap_is_held(&c.pos));
        unzap_players(&mut c.pos);
        assert_eq!((c.pos.players[frog], c.pos.g.zapped), (toad, [1 << frog, 0]));
        assert_eq!(c.pos.players.jump(frog as Slot), jump::FROG);
        assert_eq!(c.pos.players.skill_before(frog as Slot, SkillId::VeryLongLegs, SkillId::Leap), Some(true));
    }

    /// What a frog gains while zapped (item 1 of the start lane's fifth hand-back): the engine's
    /// unzap keeps the live player's temporaries (`Game::restore_original`; engine test
    /// `a_zapped_player_keeps_the_temporary_skills_of_the_original`). A Wisdom grant is the
    /// table's (`Players::grant_wisdom`, from the zapped table): while it is held the table
    /// cannot unzap; the turn start takes it away first (`refresh_players_for_turn_start`, which
    /// the drive end runs before its unzap: m37 round 11), the unzap then gives the original
    /// back. A Baleful Hex
    /// is the overlay's (`ov::HEX`): the original keeps it after the unzap, as the engine's does.
    #[test]
    fn what_a_frog_gains_while_zapped_is_never_lost_at_the_unzap() {
        use crate::steps::special_effect::zapped;
        let frog = 3usize;
        let make = || {
            let mut c = ctx();
            touchdown(&mut c);
            let mut r = *c.pos.players.raise();
            r.zap_plain = !0;
            c.pos.players.set_raise(r);
            let orig = c.pos.players[frog];
            assert!(c.pos.players.zap(frog as Slot));
            assert_eq!(c.pos.players[frog], zapped(&orig));
            c.pos.players = c.pos.players.with_own_grants();
            c.pos.g.zapped[0] = 1 << frog;
            (c, orig)
        };
        // A team-mate who can grant: the frog's Wisdom grant (Break Tackle), made from the
        // zapped table, keeps its entries.
        let (mut c, orig) = make();
        let mut g = c.pos.players[frog + 1];
        g.set_temp_props(crate::props::PropSet::EMPTY);
        let mut s = *g.skills();
        s.insert(SkillId::WisdomOfTheWhiteDwarf);
        g.set_skills(s);
        c.pos.players[frog + 1] = g;
        c.pos.players = c.pos.players.with_own_grants();
        assert!(c.pos.players.grant_wisdom(frog as Slot, 0));
        assert!(c.pos.players[frog].has_skill(SkillId::BreakTackle));
        assert!(c.pos.players.has_zap_entry(frog as Slot));
        assert!(!unzap_is_held(&c.pos));
        // (m37 round 11) The drive end takes the grant away (`refresh_players_for_turn_start`)
        // before the unzap: the drive end is held, and the original comes back without it.
        assert!(drive_end_unzap_is_held(&c.pos));
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!((c.pos.players[frog], c.pos.g.zapped), (orig, [0; 2]));
        assert!(c.pos.players.wisdom().is_none() && !c.pos.players[frog].has_skill(SkillId::BreakTackle));
        let (mut c, _) = make();
        c.pos.players[frog + 1] = g;
        c.pos.players = c.pos.players.with_own_grants();
        assert!(c.pos.players.grant_wisdom(frog as Slot, 0));
        assert!(refresh_players_for_turn_start(&mut c.pos).is_ok());
        assert!(c.pos.players.wisdom().is_none() && unzap_is_held(&c.pos));
        unzap_players(&mut c.pos);
        assert_eq!(c.pos.players[frog], orig);
        assert!(!c.pos.players[frog].has_skill(SkillId::BreakTackle));
        // The Baleful Hex on the frog stays on the original.
        let (mut c, orig) = make();
        assert!(c.pos.g.overlay.add(frog as Slot, crate::state::ov::HEX, 0));
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!((c.pos.players[frog], c.pos.g.zapped), (orig, [0; 2]));
        assert!(c.pos.g.overlay.has(frog as Slot, crate::state::ov::HEX));
    }

    #[test]
    fn the_unported_branches_report_themselves() {
        // A golden goal in a conceded game; state of the drive end that is not held.
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.half = 3;
        c.pos.g.options |= opt::OVERTIME_GOLDEN_GOAL;
        c.pos.g.end_unheld = true;
        crate::entry::assert_refused_at_entry(Flow::Unported, || run(&mut c).0);
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.drive_end_unheld = true;
        assert!(crate::entry::class_c(&c.pos).is_some());
        crate::entry::assert_refused_at_entry(Flow::Unported, || run(&mut c).0);
        // A zapped player whose original the table does not hold (not a frog): impossible
        // (m37 lane T r16, class a).
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.zapped[1] = 1 << 3;
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c).0);
        // The end of the second half with a concession; drawn with overtime the game goes on.
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.end_unheld = true;
        let before = c.pos;
        crate::entry::assert_refused_at_entry(Flow::Unported, || run(&mut c).0);
        c.pos = before;
        c.pos.g.options |= opt::OVERTIME;
        assert_eq!(run(&mut c).0, Flow::Next);
        // `the_end_of_the_game_pushes_end_game_in_the_tail`: else the game ends, no half
        // starts.
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.options |= opt::OVERTIME;
        c.pos.g.score = [1, 0];
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!((c.pos.g.half, c.pos.turn[0].turn_nr, c.pos.g.turn_mode), (2, 8, TurnMode::Setup));
        // state_mechanic.rs `reset_inducements_resets_away_team_too`: the end of the first half
        // gives a used mascot its use back.
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.turn[1].inducements = ind::CONDITIONAL_REROLL;
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.half, 2);
        assert_eq!(c.pos.turn[1].inducements, ind::CONDITIONAL_REROLL | ind::MASCOT);
        // A turn mode that goes on to the Kickoff sequence (`push_next_sequence`, `turn_mode !=
        // Regular`; a Quick Snap's, slann v underworld 63512 d130): the play, the turn and the
        // mode stay; the kick-off is pushed.
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::QuickSnap;
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert!(c.pos.g.home_playing);
        assert_eq!((c.pos.g.turn_mode, c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr), (TurnMode::QuickSnap, 3, 2));
        assert_eq!(fx.pushed()[0].step, StepId::InitKickoff);
        // A secret weapon on the pitch; one in the reserve box is not marked.
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SecretWeapon);
        let weapon = PlayerData::new([0; 5], skills, PropSet::EMPTY);
        // (util_server_game.rs `mark_played_and_secret_weapons`: the mark; a drive that ends
        // with a mark is unported.)
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, 5, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.secret_weapon_used, [1 << 6, 0]);
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, crate::geom::RSV_HOME_X, 0, RESERVE);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.players[46] = weapon;
        place(&mut c.pos, 46, 5, 5, PRONE);
        // `secret_weapon_player_is_banned_at_the_drive_end`: nothing to argue with (the option
        // is off) and no bribe: the weapon is sent off.
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        assert_eq!(c.pos.board.state(46).unwrap().base(), BANNED);
        assert_eq!(c.pos.board.coord(46), Coord::new(crate::geom::BAN_AWAY_X, 0));
        assert_eq!(c.dice.calls, 0);
        // A Wisdom of the White Dwarf grant goes (`refresh_players_for_turn_start` with
        // `enhancements_to_remove_at_end_of_turn`).
        let mut c = ctx();
        let mut wise = SkillSet::EMPTY;
        wise.insert(crate::enums::SkillId::WisdomOfTheWhiteDwarf);
        c.pos.players[5] = PlayerData::new([6, 3, 3, 4, 9], wise, PropSet::EMPTY);
        c.pos.players[6] = PlayerData::new([6, 3, 3, 4, 9], SkillSet::EMPTY, PropSet::EMPTY);
        c.pos.players = c.pos.players.with_own_grants();
        assert!(c.pos.players.grant_wisdom(6, 3));
        assert!(c.pos.players[6].has_skill(crate::enums::SkillId::SureFeet));
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.players.wisdom(), None);
        assert!(!c.pos.players[6].has_skill(crate::enums::SkillId::SureFeet) && !c.pos.players[6].wisdom_granted);
        // A table player with hasToMissTurn (m37 round 9, class a: no skill carries it, the hex
        // is the overlay entry): impossible.
        let mut hexed = PropSet::EMPTY;
        hexed.0[(prop::HAS_TO_MISS_TURN.0 >> 6) as usize] |= 1 << (prop::HAS_TO_MISS_TURN.0 & 63);
        let mut c = ctx();
        c.pos.players[6] = PlayerData::new([0; 5], SkillSet::EMPTY, hexed);
        place(&mut c.pos, 6, 5, 5, STANDING | BIT_ACTIVE);
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c).0);
        // The hex as StepBalefulHex gives it (`ov::HEX`): the player stays inactive and loses it
        // (engine: step_baleful_hex.rs::successful_hex_grants_has_to_miss_turn_property,
        // home_victim_hexed_on_away_final_turn_starts_next_half_active: a home player while the
        // away team starts is not shielded).
        let mut c = ctx();
        c.pos.players[6] = PlayerData::new([0; 5], SkillSet::EMPTY, PropSet::EMPTY);
        place(&mut c.pos, 6, 5, 5, STANDING);
        assert!(c.pos.g.overlay.add(6, crate::state::ov::HEX, 0));
        assert!(c.pos.has_to_miss_turn(6));
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.board.state(6).unwrap().0, STANDING);
        assert!(!c.pos.g.overlay.any() && !c.pos.has_to_miss_turn(6));
        // The same player on the away team while home starts is set active.
        let mut c = ctx();
        c.pos.g.home_playing = false;
        c.pos.players[40] = PlayerData::new([0; 5], SkillSet::EMPTY, hexed);
        place(&mut c.pos, 40, 5, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.board.state(40).unwrap().0, STANDING | BIT_ACTIVE);
    }

    /// (m37, class a) A step that ran before is never started again: a debug assertion.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "EndTurn started twice")]
    fn a_step_started_twice_is_a_debug_assertion() {
        let mut c = ctx();
        let mut e = Entry::new(StepId::EndTurn).with(W0, 1);
        start(&mut c, &mut e, &mut Fx::new());
    }

    fn weapon(penalty: i8, extra: &[SkillId]) -> PlayerData {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SecretWeapon);
        for k in extra {
            skills.insert(*k);
        }
        let mut p = PlayerData::new([0; 5], skills, PropSet::EMPTY);
        p.weapon_penalty = penalty;
        p
    }

    fn argue(c: &mut Ctx<SeededDice>, e: &mut Entry, slot: Option<Slot>) -> Flow {
        command(c, e, &Action::new(act::ARGUE_THE_CALL, slot.map_or(0, |s| s as i16 + 1), 0), &mut Fx::new())
    }

    /// The payload holds every state the step can be in, and a fresh entry is the engine
    /// step's default.
    #[test]
    fn the_state_round_trips_through_the_payload() {
        let fresh = state_of(&Entry::new(StepId::EndTurn));
        assert_eq!((fresh.half, fresh.turn_nr, fresh.scorer), (0, 0, NO_SLOT));
        assert_eq!((fresh.touchdown, fresh.argue, fresh.bribes, fresh.star), (None, [None; 2], [None; 2], None));
        assert!(!fresh.next_sequence_pushed && !fresh.remove_used_secret_weapons && !fresh.new_half && !fresh.end_game && !fresh.within);
        let s = State {
            half: 2,
            turn_nr: 8,
            scorer: 63,
            next_sequence_pushed: true,
            remove_used_secret_weapons: true,
            new_half: true,
            end_game: false,
            within: true,
            touchdown: Some(true),
            argue: [None, Some(true)],
            bribes: [Some(false), None],
            star: Some(false),
            argued: [1 << 15 | 1, 2],
            failed: [0, 1 << 15 | 1 << 16],
        };
        let mut e = Entry::new(StepId::EndTurn);
        assert!(store(&mut e, &s));
        assert_eq!(state_of(&e), s);
        // A value the words cannot hold is not written.
        assert!(!store(&mut e, &State { turn_nr: 64, ..s }));
        assert_eq!(state_of(&e), s);
        // Both sets: any number of players of both teams in team slots 0 to 16 (all 68 bits,
        // with every other field at its highest value); slot 17 does not fit.
        let full = (1u32 << TEAM_BITS) - 1;
        let all = State { failed: [full, full], argued: [full, full], scorer: 126, turn_nr: 63, half: 3, star: Some(true), ..s };
        assert!(store(&mut e, &all));
        assert_eq!(state_of(&e), all);
        let cases = [[full, 0], [0, full], [1, 0], [0, 1], [1 << 16, 0], [0, 1 << 16], [0b1010_1100_0011, 1 << 14 | 1 << 5 | 1]];
        for (i, argued) in cases.into_iter().enumerate() {
            for (j, failed) in cases.into_iter().enumerate() {
                let one = State { argued, failed, ..s };
                assert!(store(&mut e, &one), "{i} {j}");
                assert_eq!(state_of(&e), one, "{i} {j}");
            }
        }
        for bad in [[1 << 17, 0], [0, 1 << 17], [0, 1 << 31]] {
            assert!(!store(&mut e, &State { argued: bad, ..s }));
            assert!(!store(&mut e, &State { failed: bad, ..s }));
        }
        assert_eq!(state_of(&e), State { argued: cases[6], failed: cases[6], ..s });
        // (m37 r15) Every team slot with the continuation entry: slot 17 and up go there, and
        // a state without them leaves none.
        let mut fx = Fx::new();
        for bad in [[1 << 17, 0], [0, 1 << 17], [0, 1 << 31], [u32::MAX, u32::MAX]] {
            let one = State { argued: bad, failed: [bad[1], bad[0] | 1], ..s };
            assert!(store_with(&mut e, &one, &mut fx));
            assert_eq!(fx.conts().len(), 1);
            assert_eq!(state_of(&e), State { argued: [bad[0] & full, bad[1] & full], failed: [bad[1] & full, (bad[0] | 1) & full], ..s });
            assert_eq!(state_with(&e, fx.conts()), one);
        }
        assert!(store_with(&mut e, &s, &mut fx));
        assert!(fx.conts().is_empty());
        assert_eq!(state_with(&e, fx.conts()), s);
        assert!(!store_with(&mut e, &State { turn_nr: 64, ..s }, &mut fx));
    }

    /// The two sets do not touch the other fields of [`W0`] and [`W1`], those do not touch
    /// them, and one set does not touch the other.
    #[test]
    fn the_sets_share_the_words() {
        let mut e = Entry::new(StepId::EndTurn);
        e.p[W0] = 0x7fff;
        e.p[W1] = (1 << W1_SETS_SHIFT) - 1;
        let full = (1u32 << TEAM_BITS) - 1;
        put_failed(&mut e, [full, full]);
        assert_eq!(e.p[W0], 0x7fff);
        assert_eq!(e.p[W1], ((1 << W1_SETS_SHIFT) - 1) | 0xf << W1_SETS_SHIFT);
        assert_eq!((failed_of(&e), argued_of(&e)), ([full, full], [0, 0]));
        put_argued(&mut e, [full, 1]);
        assert_eq!((failed_of(&e), argued_of(&e)), ([full, full], [full, 1]));
        put_failed(&mut e, [0, 0]);
        assert_eq!((failed_of(&e), argued_of(&e)), ([0, 0], [full, 1]));
        put_argued(&mut e, [0, 0]);
        assert_eq!((e.p[W0], e.p[W1]), (0x7fff, (1 << W1_SETS_SHIFT) - 1));
        assert_eq!(&e.p[2..], &[0; 4]);
    }

    /// step_end_turn.rs `the_kickoff_is_pushed_once_before_the_argue_the_call_dialogs`,
    /// `argue_the_call_*`: the step waits at the away gate with the kick-off pushed, the roll
    /// decides (6 keeps the weapon, 1 bans the coach), then the home gate, then the send-off.
    #[test]
    fn the_argue_gates_wait_away_first_then_home() {
        for seed in 0..40 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            touchdown(&mut c);
            c.pos.g.options |= opt::ARGUE_THE_CALL;
            c.pos.players[6] = weapon(0, &[]);
            c.pos.players[46] = weapon(0, &[]);
            place(&mut c.pos, 6, 5, 5, STANDING);
            place(&mut c.pos, 46, 6, 5, PRONE);
            let roll = SeededDice::new(seed).d6(RollKind::Other);
            let (flow, mut e, fx) = run(&mut c);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(fx.pushed().len(), 20);
            let s = state_of(&e);
            assert_eq!((s.touchdown, s.star, s.argue, s.bribes), (Some(true), Some(false), [None, None], [None, None]));
            assert!(s.next_sequence_pushed && s.remove_used_secret_weapons && !s.within && !s.new_half && !s.end_game);
            assert_eq!((s.scorer, s.turn_nr, s.half), (5, 3, 1));
            assert_eq!((c.dice.calls, c.pos.g.secret_weapon_used), (0, [1 << 6, 1 << 14]));
            // A bribe is not the answer to the argue gate; neither is a home player.
            let mut pc = Ctx { pos: c.pos, dice: SeededDice::new(seed), path: Path::EMPTY };
            assert_eq!(command(&mut pc, &mut e.clone(), &Action::new(act::USE_BRIBE, 0, 0), &mut Fx::new()), Flow::Unported);
            assert_eq!(argue(&mut pc, &mut e.clone(), Some(6)), Flow::Unported);
            // The away coach argues for his weapon.
            assert_eq!(argue(&mut c, &mut e, Some(46)), Flow::Continue);
            let s = state_of(&e);
            assert_eq!((s.argue, s.argued, s.within), ([None, Some(true)], [0, 1 << 14], true));
            assert_eq!(c.dice.calls, 1);
            assert_eq!(c.pos.g.secret_weapon_used[1] != 0, roll < 6);
            assert_eq!(c.pos.turn[1].flag(td::COACH_BANNED), roll == 1);
            // The home coach does not.
            assert_eq!(argue(&mut c, &mut e, None), Flow::Next);
            assert_eq!(c.dice.calls, 1);
            assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
            assert_eq!(c.pos.board.state(6).unwrap().base(), BANNED);
            assert_eq!(c.pos.board.coord(6).x, crate::geom::BAN_HOME_X);
            assert_eq!(c.pos.board.state(46).unwrap().base(), if roll < 6 { BANNED } else { RESERVE });
            assert_eq!((c.pos.g.turn_mode, c.pos.g.score), (TurnMode::Setup, [1, 0]));
        }
    }

    /// (m37 r9) step_end_turn.rs `star_of_the_show_is_offered_on_a_touchdown_and_grants_a_drive_
    /// reroll` with the argue gates after it: the re-roll goes, at the last pass, to the team
    /// whose turn ended (`isHomeTurnEnding`, captured at the start), also after an off-turn
    /// touchdown, where the play has gone to the scorer's team.
    #[test]
    fn star_of_the_show_after_the_argue_gates_goes_to_the_team_whose_turn_ended() {
        for off_turn in [false, true] {
            let mut c = ctx();
            let scorer: Slot = if off_turn { 40 } else { 5 };
            if off_turn {
                place(&mut c.pos, 40, 0, 7, STANDING);
                c.pos.g.ball = Coord::new(0, 7);
                c.pos.g.ball_in_play = true;
            } else {
                touchdown(&mut c);
            }
            let mut props = PropSet::EMPTY;
            let p = prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN;
            props.0[(p.0 >> 6) as usize] |= 1 << (p.0 & 63);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::StarOfTheShow);
            c.pos.players[scorer as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, props);
            c.pos.g.options |= opt::ARGUE_THE_CALL;
            c.pos.players[6] = weapon(0, &[]);
            c.pos.players[46] = weapon(0, &[]);
            place(&mut c.pos, 6, 5, 5, STANDING);
            place(&mut c.pos, 46, 6, 5, PRONE);
            c.pos.turn[0].rerolls = 2;
            c.pos.turn[1].rerolls = 2;
            let (flow, mut e, mut fx) = run(&mut c);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(ending_home(&e), Some(true));
            let a = Action::new(act::USE_SKILL, 1, SkillId::StarOfTheShow as i16);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue, "{off_turn}");
            let s = state_of(&e);
            assert_eq!((s.star, s.argue, s.next_sequence_pushed), (Some(true), [None, None], true));
            assert_eq!(c.pos.g.home_playing, !off_turn);
            assert_eq!((c.pos.turn[0].rerolls, c.pos.turn[1].rerolls), (2, 2));
            assert_eq!(argue(&mut c, &mut e, None), Flow::Continue);
            assert_eq!(argue(&mut c, &mut e, None), Flow::Next);
            // The home team's turn ended: its re-roll, whoever scored.
            let (home, away) = (&c.pos.turn[0], &c.pos.turn[1]);
            assert_eq!((home.rerolls, home.reroll_show_star_one_drive, away.rerolls, away.reroll_show_star_one_drive), (3, 1, 2, 0), "{off_turn}");
        }
    }

    /// `argue_the_call` with Friends with the Ref (+1 unless the roll is 1) and a Bribery and
    /// Corruption re-roll (a natural 1 is rolled again, one use).
    #[test]
    fn friends_with_the_ref_and_bribery_and_corruption_change_the_argue_roll() {
        let (mut fives, mut ones) = (0, 0);
        for seed in 0..200 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            touchdown(&mut c);
            c.pos.g.options |= opt::ARGUE_THE_CALL;
            c.pos.g.friends_with_ref[1] = true;
            c.pos.turn[1].bribery_left = 1;
            c.pos.players[46] = weapon(0, &[]);
            place(&mut c.pos, 46, 6, 5, PRONE);
            let mut d = SeededDice::new(seed);
            let (first, second) = (d.d6(RollKind::Other), d.d6(RollKind::Other));
            let (flow, mut e, _) = run(&mut c);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(argue(&mut c, &mut e, Some(46)), Flow::Next);
            let last = if first == 1 { second } else { first };
            assert_eq!(c.dice.calls, 1 + (first == 1) as u64);
            assert_eq!(c.pos.turn[1].bribery_left, (first != 1) as i8);
            assert_eq!(c.pos.turn[1].flag(td::COACH_BANNED), last == 1);
            assert_eq!(c.pos.board.state(46).unwrap().base(), if last >= 5 { RESERVE } else { BANNED }, "seed {seed}");
            fives += (last == 5) as u32;
            ones += (first == 1) as u32;
        }
        assert!(fives > 0 && ones > 0);
    }

    /// `report_secret_weapons_used`: 2d6 against the penalty value, the weapon stays marked
    /// when the total reaches it. `use_secret_weapon_bribes`: a bribe a player, a d6 each, a
    /// 1 fails.
    #[test]
    fn the_penalty_roll_and_the_bribes() {
        let (mut kept, mut lost) = (0, 0);
        for seed in 0..60 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            touchdown(&mut c);
            c.pos.turn[1].bribes = 3;
            c.pos.players[44] = weapon(8, &[]);
            c.pos.players[45] = weapon(0, &[]);
            c.pos.players[46] = weapon(0, &[]);
            for s in [44, 45, 46] {
                place(&mut c.pos, s, s as i8 - 40, 5, STANDING);
            }
            // A weapon of a star player (team slot 16, after the roster) waits at the gate too.
            if seed == 0 {
                let mut far = Ctx { pos: c.pos, dice: SeededDice::new(seed), path: Path::EMPTY };
                far.pos.players[48] = weapon(0, &[]);
                place(&mut far.pos, 48, 9, 5, STANDING);
                assert_eq!(run(&mut far).0, Flow::Continue);
            }
            let mut d = SeededDice::new(seed);
            let total = d.d6(RollKind::Other) + d.d6(RollKind::Other);
            let (flow, mut e, _) = run(&mut c);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(c.dice.calls, 2);
            assert_eq!(c.pos.g.secret_weapon_used, [0, (total >= 8) as u32 * (1 << 12) | 3 << 13]);
            let s = state_of(&e);
            assert_eq!((s.argue, s.bribes), ([Some(false), Some(false)], [None, None]));
            // An argue answer is not the answer to the bribe gate.
            assert_eq!(argue(&mut Ctx { pos: c.pos, dice: SeededDice::new(0), path: Path::EMPTY }, &mut e.clone(), None), Flow::Unported);
            let a = Action { path: pick_me_up::selection(&[46, 45]).unwrap(), ..Action::new(act::BRIBE_PLAYERS, 0, 0) };
            // A step entered at the gate with a zapped player in the game (zap game 46603):
            // the drive end is not held.
            if seed == 0 {
                let mut z = Ctx { pos: c.pos, dice: SeededDice::new(seed), path: Path::EMPTY };
                z.pos.g.drive_end_unheld = true;
                assert_eq!(command(&mut z, &mut e.clone(), &a, &mut Fx::new()), Flow::Unported);
                assert_eq!(z.dice.calls, 0);
            }
            let (r46, r45) = (d.d6(RollKind::Other), d.d6(RollKind::Other));
            let flow = command(&mut c, &mut e, &a, &mut Fx::new());
            assert_eq!(c.dice.calls, 4);
            assert_eq!(c.pos.turn[1].bribes_used, 2);
            let open = total >= 8;
            // With a weapon still marked the gate asks again (a bribe is left).
            let again = open || r45 == 1 || r46 == 1;
            assert_eq!(flow, if again { Flow::Continue } else { Flow::Next }, "seed {seed}");
            if again {
                assert_eq!(state_of(&e).bribes, [None, None]);
                assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_BRIBE, 0, 0), &mut Fx::new()), Flow::Next);
                assert_eq!(c.pos.turn[1].bribes_used, 2);
                kept += 1;
            } else {
                lost += 1;
            }
            assert_eq!(c.pos.board.state(44).unwrap().base(), if open { BANNED } else { RESERVE });
            assert_eq!(c.pos.board.state(45).unwrap().base(), if r45 > 1 { RESERVE } else { BANNED });
            assert_eq!(c.pos.board.state(46).unwrap().base(), if r46 > 1 { RESERVE } else { BANNED });
            assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        }
        assert!(kept > 0 && lost > 0);
    }

    /// `secret_weapon_player_ids`: an unused I'll be back! is spent in place of the send-off,
    /// before anything is asked; `is_end_of_game`: at the end of the game the weapons are
    /// rolled for and nothing else.
    #[test]
    fn ill_be_back_and_the_end_of_the_game() {
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.options |= opt::ARGUE_THE_CALL;
        c.pos.players[46] = weapon(0, &[SkillId::IllBeBack]);
        place(&mut c.pos, 46, 6, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert!(c.pos.used[46].has(SkillId::IllBeBack));
        assert_eq!(c.pos.board.state(46).unwrap().base(), RESERVE);
        assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        // The end of the game.
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.options |= opt::ARGUE_THE_CALL;
        c.pos.players[46] = weapon(7, &[]);
        c.pos.players[47] = weapon(0, &[]);
        place(&mut c.pos, 46, 6, 5, STANDING);
        place(&mut c.pos, 47, 7, 5, STANDING);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.dice.calls, 2);
        assert!(!fx.pushed().is_empty());
        assert_eq!(c.pos.g.secret_weapon_used[1] & 1 << 15, 1 << 15);
        assert_ne!(c.pos.board.state(47).unwrap().base(), BANNED);
    }

    /// The whole turn change on the machine: END_TURN pushes the Inducement sequence over
    /// what lies below it, and INIT_INDUCEMENT stops at the window of a team with a Weather Mage.
    #[test]
    fn the_turn_change_runs_into_the_inducement_window() {
        let mut c = ctx();
        c.pos.turn[1].inducements = crate::state::ind::WEATHER;
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[Entry::new(StepId::ForgoneStalling), Entry::new(StepId::EndTurn)]));
        let mut fx = Box::new(Fx::new());
        let halt = m.run::<G>(&mut c, &mut fx);
        // INIT_INDUCEMENT has its phase (START_OF_OWN_TURN) and stops at the use-inducement prompt.
        assert_eq!(halt, Halt::Decision);
        assert_eq!(m.current().map(|e| e.step), Some(StepId::InitInducement));
        assert!(!c.pos.g.home_playing);
        let mut c = ctx();
        c.pos.turn[1].inducements = crate::state::ind::WEATHER;
        let mut e = Entry::new(StepId::InitInducement);
        init_inducement::set_param(&mut e, &Param { key: ParamKey::InducementPhase, v: init_inducement::phase::START_OF_OWN_TURN as i32 });
        assert_eq!(init_inducement::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
    }

    #[test]
    fn set_turn_mode_keeps_the_mode_before() {
        let mut pos = Position::blank();
        set_turn_mode(&mut pos, TurnMode::Regular);
        assert_eq!(pos.g.last_turn_mode, None);
        set_turn_mode(&mut pos, TurnMode::BetweenTurns);
        assert_eq!((pos.g.turn_mode, pos.g.last_turn_mode), (TurnMode::BetweenTurns, Some(TurnMode::Regular)));
        pos.g.turn_mode_null = true;
        set_turn_mode(&mut pos, TurnMode::Setup);
        assert_eq!((pos.g.turn_mode, pos.g.turn_mode_null, pos.g.last_turn_mode), (TurnMode::Setup, false, Some(TurnMode::Regular)));
    }

    /// (m37 ledger) Keen Player (`canJoinTeamIfLessThanEleven`): `prepareForSetup` makes the
    /// team's keen RESERVE players SETUP_PREVENTED when it has eleven or more RESERVE players
    /// without the property; with ten they stay RESERVE. A player out of the reserve counts for
    /// nothing, and the other team is not touched.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/special/KeenPlayer.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/util/UtilServerGame.java (prepareForSetup)
    #[test]
    fn keen_players_sit_out_when_eleven_others_are_in_reserve() {
        use crate::pstate::{RESERVE, SETUP_PREVENTED};
        let mut keen = crate::state::SkillSet::EMPTY;
        keen.insert(SkillId::KeenPlayer);
        let rig = |others: usize| {
            let mut pos = Position::blank();
            for s in 0..others {
                pos.board.set_state(s as Slot, PState(RESERVE));
            }
            // A knocked-out player (no RESERVE) and the keen player in slot 20.
            pos.board.set_state(19, PState(KNOCKED_OUT));
            pos.board.set_state(20, PState(RESERVE));
            pos.players[20].set_skills(keen);
            // The away team's keen player with eleven others.
            for s in TEAM_SLOTS..TEAM_SLOTS + 11 {
                pos.board.set_state(s as Slot, PState(RESERVE));
            }
            pos.board.set_state((TEAM_SLOTS + 20) as Slot, PState(RESERVE));
            pos.players[TEAM_SLOTS + 20].set_skills(keen);
            pos
        };
        let mut pos = rig(11);
        assert!(pos.players[20].has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN));
        assert!(pos.players[20].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE));
        prepare_for_setup(&mut pos, true);
        assert_eq!(pos.board.state(20).map(|s| s.base()), Some(SETUP_PREVENTED));
        assert_eq!(pos.board.state(0).map(|s| s.base()), Some(RESERVE));
        assert_eq!(pos.board.state((TEAM_SLOTS + 20) as Slot).map(|s| s.base()), Some(RESERVE));
        // Ten others (the knocked-out one does not count): he may play.
        let mut pos = rig(10);
        prepare_for_setup(&mut pos, true);
        assert_eq!(pos.board.state(20).map(|s| s.base()), Some(RESERVE));
        prepare_for_setup(&mut pos, false);
        assert_eq!(pos.board.state((TEAM_SLOTS + 20) as Slot).map(|s| s.base()), Some(SETUP_PREVENTED));
    }
}
