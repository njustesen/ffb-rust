//! Legal actions at every decision (F13, `docs/fast/LEGAL_ACTIONS_DESIGN.md`,
//! `docs/fast/LEGAL_ACTIONS.md`).
//!
//! [`legal`] fills a caller-owned [`LegalBuf`] with every action the waiting step takes, as
//! compact [`Code`]s; [`decode`] turns a code back into the [`Action`] the machine applies.
//! Nothing allocates: the buffer, the route table and the scratch space are fixed arrays the
//! caller keeps and reuses.
//!
//! Two ways a list is made, by the waiting step:
//!
//! - **direct** (the frequent prompts): the step's acceptance rules are evaluated without
//!   applying anything. The moves of the acting player come from the route search ([`routes`],
//!   the layered search of the parity crate's `mde::find_routes` rebuilt over arrays; one code
//!   per square and per route length that is strictly safer than every shorter one; the code's
//!   [`decode`] gives the route's squares, [`LegalBuf::prob`] the route's success probability);
//!   the declarations, the ends, the throw squares, the kick-off squares, the setup squares and
//!   the player-set answers by the steps' predicates. A few rare declarations whose sequence
//!   decides later whether anything happened are still tried.
//! - **verified** (every other prompt): a candidate set of the step (the kinds its command
//!   reads, over the argument domain they can take) filtered by applying each candidate to a
//!   copy of the machine ([`trial`]): a candidate the step turns away (it waits again on the
//!   same position, stack, dice and path) is not listed, nor one that reaches an unported
//!   branch of the fast core ([`Halt::Unported`]; counted in [`LegalBuf::unported`]).
//!
//! [`Scratch::oracle`] makes every list by trial (the direct arms off): the test oracle the
//! direct arms are compared with (`fast-bench --diff --legal-oracle`, and the unit tests).
//!
//! The one prompt kind not enumerated (the inducement purchase) returns
//! [`Status::Unsupported`], never a partial list.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::Dice;
use crate::enums::{PlayerAction, SkillId, StepId};
use crate::fastpath::{same_machine, same_position};
use crate::geom::{Coord, SQUARES};
use crate::machine::{Fx, Halt, Machine};
use crate::props::prop;
use crate::rules::{act, Action, Bb25, Ctx};
use crate::state::{Position, SkillSet};

pub mod early_stop;
pub mod odds;
pub mod prompt;
pub mod routes;
pub mod selfplay;

pub use routes::Routes;

/// One legal action: the action kind in the top byte, its arguments below
/// ([`encode`] / [`decode`]).
pub type Code = u32;

/// Codes a list holds at most. The largest list measured over the cached game sets is in
/// `docs/fast/LEGAL_ACTIONS.md` (Capacities); a list that would grow past this returns
/// [`Status::Overflow`].
pub const CAP: usize = 16384;

/// What [`legal`] found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// `buf.n` codes are listed.
    Listed,
    /// The waiting step's prompt takes an action kind this module does not enumerate.
    Unsupported(StepId),
    /// No step waits (the game is over or the machine holds no decision).
    NoDecision,
    /// The list does not fit in [`CAP`] codes.
    Overflow,
}

/// The caller-owned list: codes, the route table the move codes refer to, and counters.
pub struct LegalBuf {
    pub codes: [Code; CAP],
    pub n: usize,
    /// The routes of the acting player at the last list that held moves.
    pub routes: Routes,
    /// Candidates the last list tried and dropped because the fast core does not play the
    /// branch they reach ([`Halt::Unported`]).
    pub unported: u32,
    /// Candidates the last list tried (applies made).
    pub trials: u32,
    /// (12-29) The side table of the indexed player sets ([`PLAYERS_INDEXED`]): the masks of
    /// the sets the last list named by index, `n_sets` of them, in the order they were listed
    /// (within one set of subsets, rising mask value). Empty for every list that holds no
    /// indexed code.
    pub sets: [u32; CAP],
    pub n_sets: usize,
    /// (12-29) The last list holds only the first [`CAP`] answers in the set order: only at
    /// Mvp with more than 17 eligible players (C(18, 6) > CAP). Every listed code is legal, and
    /// so is every unlisted set of the size asked. See [`LegalBuf::truncated`].
    pub truncated: bool,
}

impl LegalBuf {
    pub fn new() -> LegalBuf {
        LegalBuf {
            codes: [0; CAP],
            n: 0,
            routes: Routes::new(),
            unported: 0,
            trials: 0,
            sets: [0; CAP],
            n_sets: 0,
            truncated: false,
        }
    }

    /// Whether the last list is cut at [`CAP`] (the field `truncated`): only an Mvp nomination
    /// over more than 17 eligible players; the MVP choice moves star player points only, never
    /// the match result.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The indexed code of the set `mask` of team `team`, its mask added to the side table;
    /// `None` when the table is full (an index past the table is never made).
    fn indexed(&mut self, kind: u8, team: u32, b: u32, mask: u32) -> Option<Code> {
        if self.n_sets == CAP {
            return None;
        }
        let i = self.n_sets;
        self.sets[i] = mask;
        self.n_sets += 1;
        Some((kind as u32) << 24 | (team & 1) << 23 | (b & 1) << 20 | PLAYERS_INDEXED | i as u32)
    }

    /// The listed codes.
    pub fn as_slice(&self) -> &[Code] {
        &self.codes[..self.n]
    }

    #[inline]
    fn push(&mut self, c: Code) -> bool {
        if self.n == CAP {
            return false;
        }
        self.codes[self.n] = c;
        self.n += 1;
        true
    }

    /// The success probability of a move code's route (1.0 for any other code).
    pub fn prob(&self, c: Code) -> f64 {
        match kind_of(c) {
            act::MOVE | act::BLITZ_MOVE => self.routes.prob(sq_of(c) as usize, arg_of(c) as usize).unwrap_or(0.0),
            _ => 1.0,
        }
    }
}

impl Default for LegalBuf {
    fn default() -> Self {
        LegalBuf::new()
    }
}

/// The apply scratch of the verified lists.
pub struct Scratch {
    fx: Fx,
    /// The trial's machine: [`Machine::copy_from`] copies the live entries only (a whole
    /// machine is mostly empty stack slots).
    m2: Machine<Action>,
    /// Every list made by trial, the direct arms off: the test oracle the direct lists are
    /// checked against (`fast-bench --legal-oracle`).
    pub oracle: bool,
    /// Counters over every trial since the caller last set them to 0 (round 4 measurement):
    /// refused trials, and accepted trials whose apply drew a die (their outcome was known
    /// once the die was drawn; only an unported branch could still turn them away).
    pub refused: u64,
    pub rolled: u64,
    /// With `time_trials`, `trial_ticks` sums the time stamp counter over the trials.
    pub time_trials: bool,
    pub trial_ticks: u64,
    /// (m37 r6, r7) [`trial`] stops a run early ([`Early`]): once a die is drawn and the table
    /// holds no blocking post-die site ([`early_stop::EARLY_STOP_ALL`]), the verdict is
    /// accepted. Debug builds and the oracle also run each stopped trial to its end and assert
    /// the same verdict. On by default since m37 r19 (`Scratch::new` takes `EARLY_STOP_ALL`,
    /// true since no blocking post-die site is left; docs/fast/COVERAGE_STATUS.md, lane S
    /// rounds 6, 7 and 19).
    pub early: bool,
    /// Trials stopped early since the caller last set it to 0.
    pub early_stops: u64,
    /// (m37 r6 measurement) With `early` and `early_probe`, each accepted trial that drew a die
    /// is counted by what kept it from stopping, at the first step that starts after the die:
    /// `early_nearest[k]` for the nearest kind `k` outside the early-stop set (the step about
    /// to start, else the stack from the top down), `early_any[k]` for every kind outside the
    /// set there, `early_no_step` when no step starts between the die and the decision.
    pub early_probe: bool,
    pub early_nearest: [u32; 256],
    pub early_any: [u32; 256],
    pub early_no_step: u32,
    /// (m37 r17) The side check ([`enable_early_side_check`]): trials stopped early whose run to
    /// the end is not accepted, by the decision's step kind and the end's verdict (0 refused,
    /// 1 unported), and by the trial's command kind.
    pub early_wrong: [[u32; 2]; 256],
    pub early_wrong_kind: [u32; 64],
    /// (m37 r21) Trials with no die drawn and the path unchanged that went on to compare the
    /// machines (`cmp[0]`), and of those, with the machines the same, to compare the positions
    /// (`cmp[1]`): see [`unchanged`].
    pub cmp: [u64; 2],
}

impl Scratch {
    pub const fn new() -> Scratch {
        Scratch {
            fx: Fx::new(),
            m2: Machine::new(),
            oracle: false,
            refused: 0,
            rolled: 0,
            time_trials: false,
            trial_ticks: 0,
            // (m37 r17) The switch: on by itself once the generated table has no blocking
            // post-die site left (the commit that brings it to 0 turns the early stop on).
            early: early_stop::EARLY_STOP_ALL,
            early_stops: 0,
            early_probe: false,
            early_nearest: [0; 256],
            early_any: [0; 256],
            early_no_step: 0,
            early_wrong: [[0; 2]; 256],
            early_wrong_kind: [0; 64],
            cmp: [0; 2],
        }
    }
}

/// A trial's run came back unchanged (no die drawn, checked by the caller first): the same
/// path, machine and position as the decision's. Counted in `cmp` (see [`Scratch::cmp`]).
#[inline(always)]
fn unchanged<D: Dice>(cmp: &mut [u64; 2], m2: &Machine<Action>, m: &Machine<Action>, c2: &Ctx<D>, ctx: &Ctx<D>) -> bool {
    if c2.path != ctx.path {
        return false;
    }
    cmp[0] += 1;
    if !same_machine(m2, m) {
        return false;
    }
    cmp[1] += 1;
    same_position(&c2.pos, &ctx.pos)
}

/// The time stamp counter (0 off x86_64): for [`Scratch::time_trials`].
#[inline(always)]
fn ticks() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        unsafe { core::arch::x86_64::_rdtsc() }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        0
    }
}

impl Default for Scratch {
    fn default() -> Self {
        Scratch::new()
    }
}

// ── The code ────────────────────────────────────────────────────────────────────────────

/// The square field's value for "no square" / "no player".
const NONE9: u32 = 0x1ff;

#[inline]
pub const fn kind_of(c: Code) -> u8 {
    (c >> 24) as u8
}
/// The player field (6 bits) of the slot form.
#[inline]
pub const fn slot_of(c: Code) -> u8 {
    ((c >> 18) & 0x3f) as u8
}
/// The square field (9 bits) of the slot form: a pitch index, a second player or "none".
#[inline]
pub const fn sq_of(c: Code) -> u32 {
    (c >> 9) & 0x1ff
}
/// The argument field (9 bits) of the slot form.
#[inline]
pub const fn arg_of(c: Code) -> u32 {
    c & 0x1ff
}
#[inline]
const fn slot_form(kind: u8, slot: u32, sq: u32, arg: u32) -> Code {
    (kind as u32) << 24 | (slot & 0x3f) << 18 | (sq & 0x1ff) << 9 | (arg & 0x1ff)
}
#[inline]
const fn small_form(kind: u8, a: u32, b: u32) -> Code {
    (kind as u32) << 24 | (a & 0xfff) << 12 | (b & 0xfff)
}
/// The bits of a player-set code's mask: the low form names the first [`PLAYER_BITS`] slots of
/// a team.
pub const PLAYER_BITS: usize = 20;
/// A list of players of team `team` (0 home, 1 away) as a bit set over the team's first
/// [`PLAYER_BITS`] slots, with `b` (0 or 1) in bit 20. The empty list has no team (team bit 0),
/// so that it has one code. Bits 21 and 22 are 0 in this form: they mark the two forms of a set
/// that names a slot past the first [`PLAYER_BITS`] ([`players_code`]).
#[inline]
const fn players_form(kind: u8, team: u32, b: u32, mask: u32) -> Code {
    let team = if mask & 0xfffff == 0 { 0 } else { team & 1 };
    (kind as u32) << 24 | team << 23 | (b & 1) << 20 | (mask & 0xfffff)
}

/// Player-set code, bit 21: the mask names slots [`HIGH_BASE`]..[`TEAM_SLOTS`] (bit i = slot
/// `HIGH_BASE + i`).
pub const PLAYERS_HIGH: u32 = 1 << 21;
/// Player-set code, bit 22: one to four team slots of 5 bits each (bits 0-4, 5-9, 10-14,
/// 15-19), increasing, the last one repeated in the unused fields.
pub const PLAYERS_SPARSE: u32 = 1 << 22;
/// The first slot of the [`PLAYERS_HIGH`] form's mask.
pub const HIGH_BASE: usize = TEAM_SLOTS - PLAYER_BITS;
/// (12-29) Player-set code, bits 21 and 22 both set (a combination no other form uses): the
/// indexed set. Bits 0-19 are an index into the list's side table [`LegalBuf::sets`], which
/// holds the set's mask (a bit a team slot, all [`TEAM_SLOTS`]); team in bit 23 and `b` in bit
/// 20 as in the other forms. Only a set no plain form can hold gets one (five or more players
/// spanning slots below [`HIGH_BASE`] and at or past [`PLAYER_BITS`]): a team of at most
/// [`PLAYER_BITS`] players never sees one. The code is valid with its own list only
/// ([`decode`], [`encode_in`]).
pub const PLAYERS_INDEXED: u32 = PLAYERS_HIGH | PLAYERS_SPARSE;

/// Whether `c` is a player-set code of the indexed form ([`PLAYERS_INDEXED`]).
#[inline]
pub const fn is_indexed(c: Code) -> bool {
    matches!(form(kind_of(c)), Form::Players) && c & PLAYERS_INDEXED == PLAYERS_INDEXED
}

/// The code of the set `mask` (a bit a team slot, all [`TEAM_SLOTS`]) of team `team`, `b` 0 or 1.
/// A set within the first [`PLAYER_BITS`] slots keeps the low form ([`players_form`], the only
/// form before 12-27, so every code of such a set is unchanged); else the [`PLAYERS_HIGH`] form
/// when the set lies within slots [`HIGH_BASE`].., else the [`PLAYERS_SPARSE`] form when it has
/// at most four players. `None` for a set of five or more players that spans slots below
/// [`HIGH_BASE`] and at or past [`PLAYER_BITS`] (no list met one: `Unsupported`, never cut).
#[inline]
pub const fn players_code(kind: u8, team: u32, b: u32, mask: u32) -> Option<Code> {
    if mask >> PLAYER_BITS == 0 {
        return Some(players_form(kind, team, b, mask));
    }
    let head = (kind as u32) << 24 | (team & 1) << 23 | (b & 1) << 20;
    if mask & ((1 << HIGH_BASE) - 1) == 0 {
        return Some(head | PLAYERS_HIGH | mask >> HIGH_BASE);
    }
    if mask.count_ones() > 4 {
        return None;
    }
    let mut fields = 0u32;
    let mut rest = mask;
    let mut last = 0u32;
    let mut j = 0;
    while j < 4 {
        if rest != 0 {
            last = rest.trailing_zeros();
            rest &= rest - 1;
        }
        fields |= last << (5 * j);
        j += 1;
    }
    Some(head | PLAYERS_SPARSE | fields)
}

/// The team (0 home, 1 away) and the set (a bit a team slot) of a player-set code, any plain
/// form (an indexed code, [`PLAYERS_INDEXED`], needs its list: [`decode`]).
#[inline]
pub const fn players_of(c: Code) -> (u32, u32) {
    let team = (c >> 23) & 1;
    let mask = if c & PLAYERS_SPARSE != 0 {
        let mut m = 0u32;
        let mut j = 0;
        while j < 4 {
            m |= 1 << ((c >> (5 * j)) & 0x1f);
            j += 1;
        }
        m
    } else if c & PLAYERS_HIGH != 0 {
        (c & 0xfffff) << HIGH_BASE
    } else {
        c & 0xfffff
    };
    (team, mask)
}

/// The form of a kind's code.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// The acting player, the target square, the route length (decoded through the routes).
    Route,
    /// `a` a pitch square (packed), `b` small.
    SquareA,
    /// `a` a player, `b` a pitch square (packed).
    SlotSquare,
    /// `a` a player, `b` small (or [`crate::steps::NO_PLAYER`] for ACTIVATE_BLOCK).
    SlotArg,
    /// `a` a player, `b` = low byte | second player << 8 | [`act::FIRED`].
    SlotTarget,
    /// `a` and `b` in 12 bits each.
    Small,
    /// The answer is a list of players of one team (a path): a bit set ([`players_form`]).
    Players,
    /// `a` small (6 bits, in the player field), `b` a pitch square (packed): the wizard's spell
    /// and its square.
    ArgSquare,
    /// `a` in 15 bits (bits 14..0), `b` 0: the multiple block's target pair
    /// (`steps::multi_block::pair_of`, the STAB bit 14).
    Wide,
    /// An action this code cannot hold (the purchases, a list in `Action::path`).
    NoCode,
}

const fn form(kind: u8) -> Form {
    match kind {
        act::MOVE | act::BLITZ_MOVE => Form::Route,
        act::PUSH_TO
        | act::KICK_BALL
        | act::PASS
        | act::PUNT
        | act::PLACE_BALL_SQUARE
        | act::HIT_AND_RUN
        | act::TRICKSTER_MOVE
        | act::SWOOP
        | act::RAIDING_PARTY_TARGET
        | act::FURIOUS_OUTBURST_SQUARE => Form::SquareA,
        act::PLACE_PLAYER | act::THROW_TEAM_MATE => Form::SlotSquare,
        act::ACTIVATE
        | act::ACTIVATE_BLOCK
        | act::SELECT_PLAYER
        | act::BLOCK
        | act::TOUCHBACK
        | act::HAND_OFF
        | act::SAVAGERY_TARGET
        | act::USE_APOTHECARY
        | act::KEYWORD_SELECTION => Form::SlotArg,
        act::ACTIVATE_WITH_TARGET | act::ACTIVATE_SKILL_MOVE => Form::SlotTarget,
        act::MVP_NOMINATION
        | act::PICK_ME_UP
        | act::KICKOFF_CHOICE
        | act::ARGUE_PLAYERS
        | act::BRIBE_PLAYERS
        | act::DWARFEN_WISDOM_CHOICE => {
            Form::Players
        }
        act::WIZARD_SPELL => Form::ArgSquare,
        act::MULTI_BLOCK => Form::Wide,
        act::BUY_INDUCEMENTS => Form::NoCode,
        _ => Form::Small,
    }
}

#[inline]
fn pitch_index(packed: i16) -> Option<u32> {
    let c = Coord::unpack(packed);
    if c.is_on_pitch() {
        Some(c.index() as u32)
    } else {
        None
    }
}

/// Rows of the home reserve box a code can name (after the pitch squares in the 9-bit field).
const RESERVE_ROWS: u32 = NONE9 - SQUARES as u32;

/// The square field of a player+square code: a pitch index, or `SQUARES + row` for a row of the
/// home team's reserve box (the setup's "back to the reserve", in the command's home frame).
#[inline]
fn square_or_reserve(packed: i16) -> Option<u32> {
    let c = Coord::unpack(packed);
    if c.is_on_pitch() {
        Some(c.index() as u32)
    } else if c.x == crate::geom::RSV_HOME_X && c.y >= 0 && (c.y as u32) < RESERVE_ROWS {
        Some(SQUARES as u32 + c.y as u32)
    } else {
        None
    }
}

/// The square of [`square_or_reserve`]'s field.
#[inline]
fn square_or_reserve_of(sq: u32) -> Coord {
    if (sq as usize) < SQUARES {
        Coord::from_index(sq as usize)
    } else {
        Coord::new(crate::geom::RSV_HOME_X, (sq - SQUARES as u32) as i8)
    }
}

#[inline]
fn player6(v: i16) -> Option<u32> {
    if (0..SLOTS as i16).contains(&v) {
        Some(v as u32)
    } else {
        None
    }
}

/// The code of an action without a path (a move's code is made by the route list). `None`
/// for an action the code cannot hold.
pub fn encode(a: &Action) -> Option<Code> {
    let c = match form(a.kind) {
        Form::Route | Form::NoCode => return None,
        Form::ArgSquare => {
            if !(0..0x40).contains(&a.a) {
                return None;
            }
            slot_form(a.kind, a.a as u32, pitch_index(a.b)?, 0)
        }
        Form::Wide => {
            if a.a < 0 || a.b != 0 {
                return None;
            }
            (a.kind as u32) << 24 | a.a as u32
        }
        // A list of players of one team (the slots in the path's x, `pick_me_up::selection`),
        // held as a set: the order of the list is not kept (the code decodes in slot order).
        Form::Players => {
            if a.a != 0 || !(0..2).contains(&a.b) {
                return None;
            }
            let mut mask = 0u32;
            let mut team = 0u32;
            for (k, c) in a.path.as_slice().iter().enumerate() {
                let s = player6(c.x as i16)? as usize;
                let (t, i) = ((s / TEAM_SLOTS) as u32, s % TEAM_SLOTS);
                if k > 0 && t != team || mask & 1 << i != 0 {
                    return None;
                }
                team = t;
                mask |= 1 << i;
            }
            players_code(a.kind, team, a.b as u32, mask)?
        }
        Form::SquareA => {
            if !(0..512).contains(&a.b) {
                return None;
            }
            slot_form(a.kind, 0, pitch_index(a.a)?, a.b as u32)
        }
        Form::SlotSquare => slot_form(a.kind, player6(a.a)?, square_or_reserve(a.b)?, 0),
        Form::SlotArg => {
            let arg = if a.kind == act::ACTIVATE_BLOCK && a.b == crate::steps::NO_PLAYER {
                NONE9
            } else if (0..NONE9 as i16).contains(&a.b) {
                a.b as u32
            } else {
                return None;
            };
            slot_form(a.kind, player6(a.a)?, 0, arg)
        }
        Form::SlotTarget => {
            let low = (a.b & 0xff) as u32;
            let target = ((a.b >> 8) & 0x3f) as u32;
            let fired = (a.b & act::FIRED != 0) as u32;
            if a.b < 0 || low >= 0x100 || a.b & !(0xff | 0x3f << 8 | act::FIRED) != 0 {
                return None;
            }
            slot_form(a.kind, player6(a.a)?, target, low | fired << 8)
        }
        Form::Small => {
            if !(0..0x1000).contains(&a.a) || !(0..0x1000).contains(&a.b) {
                return None;
            }
            small_form(a.kind, a.a as u32, a.b as u32)
        }
    };
    Some(c)
}

/// A key of `c` that does not depend on its list: the code itself, or for an indexed player
/// set its head and its mask (two lists of the same sets compare equal by it).
pub fn list_key(c: Code, buf: &LegalBuf) -> u64 {
    if is_indexed(c) {
        let i = (c & 0xfffff) as usize;
        let mask = if i < buf.n_sets { buf.sets[i] } else { 0 };
        (c & !0xfffff) as u64 | (mask as u64) << 32
    } else {
        c as u64
    }
}

/// [`encode`] against the list `buf`: a player set no plain form holds gets the indexed code
/// of `buf`'s side table that holds it ([`PLAYERS_INDEXED`]), `None` when the table does not.
pub fn encode_in(a: &Action, buf: &LegalBuf) -> Option<Code> {
    if let Some(c) = encode(a) {
        return Some(c);
    }
    if form(a.kind) != Form::Players || a.a != 0 || !(0..2).contains(&a.b) || buf.n_sets == 0 {
        return None;
    }
    let mut mask = 0u32;
    let mut team = 0u32;
    for (k, c) in a.path.as_slice().iter().enumerate() {
        let s = player6(c.x as i16)? as usize;
        let (t, i) = ((s / TEAM_SLOTS) as u32, s % TEAM_SLOTS);
        if k > 0 && t != team || mask & 1 << i != 0 {
            return None;
        }
        team = t;
        mask |= 1 << i;
    }
    let head = (a.kind as u32) << 24 | team << 23 | (a.b as u32) << 20 | PLAYERS_INDEXED;
    buf.as_slice().iter().copied().find(|&c| c & !0xfffff == head && buf.sets.get((c & 0xfffff) as usize) == Some(&mask) && ((c & 0xfffff) as usize) < buf.n_sets)
}

/// The action of a code from this buffer's last list.
pub fn decode(c: Code, buf: &LegalBuf) -> Action {
    let kind = kind_of(c);
    match form(kind) {
        Form::Route => {
            let mut a = Action::new(kind, 0, 0);
            a.path = buf.routes.path(sq_of(c) as usize, arg_of(c) as usize);
            a
        }
        Form::SquareA => Action::new(kind, Coord::from_index(sq_of(c) as usize).pack(), arg_of(c) as i16),
        Form::SlotSquare => Action::new(kind, slot_of(c) as i16, square_or_reserve_of(sq_of(c)).pack()),
        Form::ArgSquare => Action::new(kind, slot_of(c) as i16, Coord::from_index(sq_of(c) as usize).pack()),
        Form::NoCode => Action::new(kind, 0, 0),
        Form::Wide => Action::new(kind, (c & 0x7fff) as i16, 0),
        Form::SlotArg => {
            let b = if kind == act::ACTIVATE_BLOCK && arg_of(c) == NONE9 { crate::steps::NO_PLAYER } else { arg_of(c) as i16 };
            Action::new(kind, slot_of(c) as i16, b)
        }
        Form::SlotTarget => {
            let arg = arg_of(c);
            let b = (arg & 0xff) as i16 | (sq_of(c) as i16) << 8 | if arg & 0x100 != 0 { act::FIRED } else { 0 };
            Action::new(kind, slot_of(c) as i16, b)
        }
        Form::Small => Action::new(kind, ((c >> 12) & 0xfff) as i16, (c & 0xfff) as i16),
        Form::Players => {
            let mut a = Action::new(kind, 0, ((c >> 20) & 1) as i16);
            let (team, mask) = if c & PLAYERS_INDEXED == PLAYERS_INDEXED {
                // The indexed form: the mask from the list's side table (an index past it, a
                // code of another list, decodes to the empty list).
                let i = (c & 0xfffff) as usize;
                debug_assert!(i < buf.n_sets, "an indexed player set past its list's table");
                ((c >> 23) & 1, if i < buf.n_sets { buf.sets[i] } else { 0 })
            } else {
                players_of(c)
            };
            let base = team as usize * TEAM_SLOTS;
            let mut slots = [NO_SLOT; TEAM_SLOTS];
            let mut n = 0;
            for i in 0..TEAM_SLOTS {
                if mask & 1 << i != 0 {
                    slots[n] = (base + i) as Slot;
                    n += 1;
                }
            }
            a.path = crate::steps::pick_me_up::selection(&slots[..n]).unwrap_or(crate::geom::Path::EMPTY);
            a
        }
    }
}

// ── The verified candidates ─────────────────────────────────────────────────────────────

/// What a candidate does to a copy of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trial {
    /// The machine moved on (a new decision, the end of the game).
    Accepted,
    /// The step waits again on the same position, stack, dice and path: turned away.
    Refused,
    /// The candidate reaches a branch the fast core does not play.
    Unported,
}

/// Applies `a` to copies of `m` and `ctx`. With [`Scratch::early`] the run stops as soon as
/// its verdict is known to be accepted ([`Early`]).
pub fn trial<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch) -> Trial {
    if !s.early {
        return trial_and(m, ctx, a, s, |_| false).0;
    }
    trial_with_early_stop(m, ctx, a, s)
}

/// [`trial`] with [`Scratch::early`], kept out of line: the second machine instantiation
/// ([`Early`]) inlined into every [`trial`] slowed the default trials (lineman InitMoving
/// about a quarter per trial).
#[cold]
#[inline(never)]
fn trial_with_early_stop<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch) -> Trial {
    let t0 = if s.time_trials { ticks() } else { 0 };
    let (t, stopped) = trial_early(m, ctx, a, s);
    if s.time_trials {
        s.trial_ticks += ticks().wrapping_sub(t0);
    }
    if stopped {
        s.early_stops += 1;
        let mode = EARLY_SIDE.load(core::sync::atomic::Ordering::Relaxed);
        let side = mode == 1;
        if mode != 2 && (cfg!(debug_assertions) || s.oracle || side) {
            let full = trial_inner(m, ctx, a, s, |_| false).0;
            if side {
                if full != Trial::Accepted {
                    // By the decision's step and the trial's command kind, refused (0) or
                    // unported (1) when run to its end.
                    let step = m.current().map_or(0, |e| e.step as usize);
                    s.early_wrong[step][(full == Trial::Unported) as usize] += 1;
                    s.early_wrong_kind[a.kind as usize & 63] += 1;
                }
            } else {
                assert_eq!(full, Trial::Accepted, "a trial stopped early is not accepted when run to its end: {a:?}");
            }
        }
    }
    t
}

std::thread_local! {
    /// The main-stream draws at the decision of the trial [`Early`] runs.
    static EARLY_FROM: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
    /// [`Scratch::early_probe`]: 0 off, 1 armed (no step started after the die yet), 2 seen.
    static EARLY_PROBE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// What the probe saw: the nearest kind outside the set, and every kind outside it.
    static EARLY_SEEN: std::cell::Cell<(u8, [u64; 4])> = const { std::cell::Cell::new((0, [0; 4])) };
}

/// The probe at the first step that starts after the die: `e` about to start over `m`'s stack.
#[cold]
fn early_probe_record(m: &Machine<Action>, e: &crate::stack::Entry) {
    let mut nearest = None;
    let mut any = [0u64; 4];
    let mut note = |step: StepId| {
        if !in_early_set(step) {
            let k = step as usize;
            any[k >> 6] |= 1 << (k & 63);
            if nearest.is_none() {
                nearest = Some(k as u8);
            }
        }
    };
    note(e.step);
    for x in m.stack.entries().iter().rev() {
        note(x.step);
    }
    EARLY_SEEN.with(|s| s.set((nearest.unwrap_or(u8::MAX), any)));
    EARLY_PROBE.with(|p| p.set(2));
}

/// (m37 r7) Whether a trial's verdict is settled at its first die: no blocking post-die site is
/// left in the whole table ([`early_stop::EARLY_STOP_ALL`], generated). The whole-stack rule of
/// round 6 could never hold: the turn-structure base, outside the set, is under every stack.
#[inline(always)]
fn settled_at_first_die() -> bool {
    #[cfg(test)]
    if let Some(settled) = EARLY_FORCE_SETTLED.with(|f| f.get()) {
        return settled;
    }
    early_stop::EARLY_STOP_ALL || EARLY_SIDE.load(core::sync::atomic::Ordering::Relaxed) != 0
}

/// (m37 r17) The side runs of the early stop: every trial stops at its first die as if the
/// table had no blocking post-die site. 0 off (every other run); 1 the check: each stopped
/// trial is also run to its end and counted when its verdict differs
/// ([`Scratch::early_wrong`]), not asserted (`fast-bench --legal-early`); 2 the stop alone,
/// unchecked, for the speed measurement (`fast-bench --selfplay --early-unchecked`).
static EARLY_SIDE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

/// Turns the side check on for the process ([`EARLY_SIDE`] 1).
pub fn enable_early_side_check() {
    EARLY_SIDE.store(1, core::sync::atomic::Ordering::Relaxed);
}

/// Turns the unchecked early stop on for the process, for a measurement only ([`EARLY_SIDE`] 2).
pub fn enable_early_unchecked() {
    EARLY_SIDE.store(2, core::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
std::thread_local! {
    /// Tests: [`settled_at_first_die`] as if the table had no blocking post-die site
    /// (`Some(true)`) or had one (`Some(false)`, m37 r19: the table has none since lane T's
    /// c32cba6f4); `None` reads the generated table.
    static EARLY_FORCE_SETTLED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// Tests (m37 r8): [`in_early_set`] reads this tiny set in place of the generated one, so the
    /// early-stop tests do not depend on which kinds the table puts in the set.
    static EARLY_TEST_SET: std::cell::Cell<Option<&'static [StepId]>> = const { std::cell::Cell::new(None) };
}

/// Whether `step` is in the early-stop set (generated, [`early_stop::early_stop`]).
#[inline(always)]
fn in_early_set(step: StepId) -> bool {
    #[cfg(test)]
    if let Some(set) = EARLY_TEST_SET.with(|s| s.get()) {
        return set.contains(&step);
    }
    early_stop::early_stop(step)
}

/// [`Bb25`] with an early stop (m37 r6, r7): before a step starts, when a die has been drawn
/// since the decision ([`EARLY_FROM`]) and the verdict is settled at the first die
/// ([`settled_at_first_die`]), the run halts as at a decision (the step left about to start,
/// not waiting). Nothing the run can still reach turns the command away
/// (`docs/fast/UNPORTED_SITES.md`), and a trial that drew a die is accepted.
struct Early<D>(core::marker::PhantomData<D>);

impl<D: Dice> crate::machine::Steps for Early<D> {
    type Ctx = Ctx<D>;
    type Action = Action;

    #[inline]
    fn ported(step: StepId) -> bool {
        <Bb25<D> as crate::machine::Steps>::ported(step)
    }
    #[inline]
    fn start(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, fx: &mut Fx) -> crate::machine::Flow {
        <Bb25<D> as crate::machine::Steps>::start(ctx, e, fx)
    }
    #[inline]
    fn command(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, a: &Action, fx: &mut Fx) -> crate::machine::Flow {
        <Bb25<D> as crate::machine::Steps>::command(ctx, e, a, fx)
    }
    #[inline]
    fn set_param(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, p: &crate::machine::Param) -> crate::machine::Recv {
        <Bb25<D> as crate::machine::Steps>::set_param(ctx, e, p)
    }
    #[inline]
    fn takes(step: StepId, key: crate::enums::ParamKey) -> bool {
        <Bb25<D> as crate::machine::Steps>::takes(step, key)
    }
    #[inline]
    fn shortcut(m: &mut Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<Halt> {
        <Bb25<D> as crate::machine::Steps>::shortcut(m, ctx, a)
    }
    #[inline]
    fn tail(m: &mut Machine<Action>, ctx: &mut Ctx<D>, e: &crate::stack::Entry) -> crate::machine::Tail {
        if ctx.dice.main_calls() != EARLY_FROM.with(|f| f.get()) {
            if EARLY_PROBE.with(|p| p.get()) == 1 {
                early_probe_record(m, e);
            }
            if settled_at_first_die() {
                m.resume_at(*e);
                return crate::machine::Tail::Decision;
            }
        }
        <Bb25<D> as crate::machine::Steps>::tail(m, ctx, e)
    }
    #[inline]
    fn on_push(ctx: &mut Ctx<D>, seq: &[crate::stack::Entry]) {
        <Bb25<D> as crate::machine::Steps>::on_push(ctx, seq)
    }
    #[inline]
    fn finished(ctx: &Ctx<D>) -> bool {
        <Bb25<D> as crate::machine::Steps>::finished(ctx)
    }
    #[inline]
    fn dice_drawn(ctx: &Ctx<D>) -> u64 {
        ctx.dice.main_calls()
    }
}

/// [`trial_inner`] on [`Early`], and whether the run stopped early.
#[inline]
fn trial_early<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch) -> (Trial, bool) {
    let m2 = &mut s.m2;
    m2.copy_from(m);
    let mut c2 = Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path };
    let from = ctx.dice.main_calls();
    EARLY_FROM.with(|f| f.set(from));
    if s.early_probe {
        EARLY_PROBE.with(|p| p.set(1));
    }
    let r = match m2.apply::<Early<D>>(&mut c2, a, &mut s.fx) {
        Halt::Unported(_) | Halt::Overflow => (Trial::Unported, false),
        Halt::Decision => {
            let rolled = c2.dice.main_calls() != from;
            let m2 = &s.m2;
            if !m2.is_waiting() {
                // Stopped early: a die was drawn.
                s.rolled += 1;
                (Trial::Accepted, true)
            } else if !rolled && unchanged(&mut s.cmp, m2, m, &c2, ctx) {
                s.refused += 1;
                (Trial::Refused, false)
            } else {
                s.rolled += rolled as u64;
                (Trial::Accepted, false)
            }
        }
        Halt::Empty | Halt::Finished => (Trial::Accepted, false),
    };
    if s.early_probe {
        if r == (Trial::Accepted, false) && c2.dice.main_calls() != from {
            if EARLY_PROBE.with(|p| p.get()) == 2 {
                let (nearest, any) = EARLY_SEEN.with(|x| x.get());
                if nearest != u8::MAX {
                    s.early_nearest[nearest as usize] += 1;
                }
                for k in 0..256 {
                    if any[k >> 6] >> (k & 63) & 1 != 0 {
                        s.early_any[k] += 1;
                    }
                }
            } else {
                s.early_no_step += 1;
            }
        }
        EARLY_PROBE.with(|p| p.set(0));
    }
    r
}

/// [`trial`], and `look` on the machine where the trial stopped at a decision (`false` for any
/// other halt).
#[inline]
fn trial_and<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch, look: impl Fn(&Machine<Action>) -> bool) -> (Trial, bool) {
    if s.time_trials {
        let t0 = ticks();
        let r = trial_inner(m, ctx, a, s, look);
        s.trial_ticks += ticks().wrapping_sub(t0);
        return r;
    }
    trial_inner(m, ctx, a, s, look)
}

#[inline(always)]
fn trial_inner<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch, look: impl Fn(&Machine<Action>) -> bool) -> (Trial, bool) {
    let m2 = &mut s.m2;
    m2.copy_from(m);
    let mut c2 = Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path };
    match m2.apply::<Bb25<D>>(&mut c2, a, &mut s.fx) {
        Halt::Unported(_) | Halt::Overflow => (Trial::Unported, false),
        Halt::Decision => {
            // (The cheap tests first: a die rolled or the path changed answers at once.)
            let rolled = c2.dice.main_calls() != ctx.dice.main_calls();
            let m2 = &s.m2;
            let t = if !rolled && unchanged(&mut s.cmp, m2, m, &c2, ctx) {
                s.refused += 1;
                Trial::Refused
            } else {
                s.rolled += rolled as u64;
                Trial::Accepted
            };
            (t, look(&s.m2))
        }
        Halt::Empty | Halt::Finished => (Trial::Accepted, false),
    }
}

/// The rule set of [`throw_snapshot`]: [`Bb25`] by the step machine alone (no shortcut, no
/// tail), StepThrowTeamMate unported, so a run halts just before the throw starts (the halted
/// step left as the current one, about to start).
struct UpToThrow<D>(core::marker::PhantomData<D>);

impl<D: Dice> crate::machine::Steps for UpToThrow<D> {
    type Ctx = Ctx<D>;
    type Action = Action;

    fn ported(step: StepId) -> bool {
        step != StepId::ThrowTeamMate && <Bb25<D> as crate::machine::Steps>::ported(step)
    }
    fn start(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, fx: &mut Fx) -> crate::machine::Flow {
        <Bb25<D> as crate::machine::Steps>::start(ctx, e, fx)
    }
    fn command(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, a: &Action, fx: &mut Fx) -> crate::machine::Flow {
        <Bb25<D> as crate::machine::Steps>::command(ctx, e, a, fx)
    }
    fn set_param(ctx: &mut Ctx<D>, e: &mut crate::stack::Entry, p: &crate::machine::Param) -> crate::machine::Recv {
        <Bb25<D> as crate::machine::Steps>::set_param(ctx, e, p)
    }
    fn takes(step: StepId, key: crate::enums::ParamKey) -> bool {
        <Bb25<D> as crate::machine::Steps>::takes(step, key)
    }
    fn on_push(ctx: &mut Ctx<D>, seq: &[crate::stack::Entry]) {
        <Bb25<D> as crate::machine::Steps>::on_push(ctx, seq)
    }
    fn finished(ctx: &Ctx<D>) -> bool {
        <Bb25<D> as crate::machine::Steps>::finished(ctx)
    }
    fn dice_drawn(ctx: &Ctx<D>) -> u64 {
        ctx.dice.main_calls()
    }
}

/// A team-mate throw's square in range, run up to the throw: the machine and context just
/// before StepThrowTeamMate starts, when the run gets there without a halt and holds the square
/// as the pass coordinate (the first thing that reads it, and only for its distance band). For
/// every square of the band the run up to there is alike but for that coordinate.
fn throw_snapshot<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, c: Coord, s: &mut Scratch) -> Option<(Machine<Action>, Ctx<D>)> {
    let mut m2 = Machine::new();
    m2.copy_from(m);
    let mut c2 = Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path };
    match m2.apply::<UpToThrow<D>>(&mut c2, a, &mut s.fx) {
        Halt::Unported(StepId::ThrowTeamMate) if m2.current().is_some_and(|e| e.step == StepId::ThrowTeamMate) && c2.pos.g.pass_coordinate == c => {
            Some((m2, c2))
        }
        _ => None,
    }
}

/// [`trial`] of a team-mate throw to `c` from its band's [`throw_snapshot`]: the rest of the run
/// with `c` as the pass coordinate, judged against the decision as a trial is; and whether it
/// stopped with the throw not made ([`Lister::try_before_throw`]).
fn trial_from_throw<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, snap: &(Machine<Action>, Ctx<D>), c: Coord, s: &mut Scratch) -> (Trial, bool) {
    let t0 = if s.time_trials { ticks() } else { 0 };
    let r = if s.early { throw_with_early_stop(m, ctx, snap, c, s) } else { throw_whole(m, ctx, snap, c, s) };
    if s.time_trials {
        s.trial_ticks += ticks().wrapping_sub(t0);
    }
    r
}

/// (m37 r17) [`trial_from_throw`] with [`Scratch::early`]: the rest of the run on [`Early`],
/// stopped at the first step start after a die once the verdict is settled at the first die
/// (the throw's own die). Checked as [`trial_with_early_stop`] checks: a debug build, the
/// oracle and the side check run the stopped trial whole too (m37 r17: the team-mate throw's
/// trials were half of k1_scope's list time and never took the early stop).
#[cold]
#[inline(never)]
fn throw_with_early_stop<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, snap: &(Machine<Action>, Ctx<D>), c: Coord, s: &mut Scratch) -> (Trial, bool) {
    let m2 = &mut s.m2;
    m2.copy_from(&snap.0);
    let mut c2 = Ctx { pos: snap.1.pos, dice: snap.1.dice.clone(), path: snap.1.path };
    c2.pos.g.pass_coordinate = c;
    let from = ctx.dice.main_calls();
    EARLY_FROM.with(|f| f.set(from));
    let r = match m2.run_tailed::<Early<D>>(&mut c2, &mut s.fx) {
        Halt::Unported(_) | Halt::Overflow => return (Trial::Unported, false),
        Halt::Empty | Halt::Finished => return (Trial::Accepted, false),
        Halt::Decision => {
            if !s.m2.is_waiting() {
                s.rolled += 1;
                s.early_stops += 1;
                (Trial::Accepted, false)
            } else {
                let rolled = c2.dice.main_calls() != from;
                let t = if !rolled && unchanged(&mut s.cmp, &s.m2, m, &c2, ctx) {
                    s.refused += 1;
                    Trial::Refused
                } else {
                    s.rolled += rolled as u64;
                    Trial::Accepted
                };
                return (t, before_throw(&s.m2));
            }
        }
    };
    let mode = EARLY_SIDE.load(core::sync::atomic::Ordering::Relaxed);
    if mode != 2 && (cfg!(debug_assertions) || s.oracle || mode == 1) {
        // (The verdict only: a stopped run reports the throw made, `false`, which costs the
        // band's shortcut at most; the band reuses a verdict only on `true`.)
        let full = throw_whole(m, ctx, snap, c, s);
        if mode == 1 {
            if full.0 != r.0 {
                let step = m.current().map_or(0, |e| e.step as usize);
                s.early_wrong[step][(full.0 == Trial::Unported) as usize] += 1;
                s.early_wrong_kind[act::THROW_TEAM_MATE as usize & 63] += 1;
            }
        } else {
            assert_eq!(full.0, r.0, "a team-mate throw stopped early is not accepted when run to its end");
        }
    }
    r
}

/// [`trial_from_throw`] run to its end.
fn throw_whole<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, snap: &(Machine<Action>, Ctx<D>), c: Coord, s: &mut Scratch) -> (Trial, bool) {
    let m2 = &mut s.m2;
    m2.copy_from(&snap.0);
    let mut c2 = Ctx { pos: snap.1.pos, dice: snap.1.dice.clone(), path: snap.1.path };
    c2.pos.g.pass_coordinate = c;
    match m2.run_tailed::<Bb25<D>>(&mut c2, &mut s.fx) {
        Halt::Unported(_) | Halt::Overflow => (Trial::Unported, false),
        Halt::Decision => {
            let rolled = c2.dice.main_calls() != ctx.dice.main_calls();
            let t = if !rolled && unchanged(&mut s.cmp, &s.m2, m, &c2, ctx) {
                s.refused += 1;
                Trial::Refused
            } else {
                s.rolled += rolled as u64;
                Trial::Accepted
            };
            (t, before_throw(&s.m2))
        }
        Halt::Empty | Halt::Finished => (Trial::Accepted, false),
    }
}

/// A machine stopped with the team-mate throw not made: StepThrowTeamMate waits or is still on
/// the stack.
fn before_throw(m2: &Machine<Action>) -> bool {
    m2.current().is_some_and(|e| e.step == StepId::ThrowTeamMate) || m2.stack.entries().iter().any(|e| e.step == StepId::ThrowTeamMate)
}

/// What [`Lister::put_subsets`] did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subsets {
    Listed,
    /// More subsets than the buffer has room for.
    Full,
    /// A subset without a code ([`players_code`]).
    Unencodable,
}

/// The list being made: the buffer, the machine and the scratch.
struct Lister<'a, D: Dice + Clone> {
    m: &'a Machine<Action>,
    ctx: &'a Ctx<D>,
    buf: &'a mut LegalBuf,
    s: &'a mut Scratch,
    overflow: bool,
    /// The direct arms are on (not [`Scratch::oracle`]).
    direct: bool,
    /// The first steps of the route table's search in this list.
    searched: Option<[bool; 8]>,
    /// The codes (start, count) of the route table listed for one kind in a regular turn, for
    /// the other kind of the same table.
    route_block: Option<(usize, usize)>,
    /// The waiting step.
    step: StepId,
}

impl<D: Dice + Clone> Lister<'_, D> {
    /// Lists `c` without a trial (a direct arm).
    #[inline]
    fn put(&mut self, c: Code) {
        if !self.buf.push(c) {
            self.overflow = true;
        }
    }

    /// (12-29) The first sets of `k` players of `eligible` in the set order (rising mask value),
    /// as many as the buffer holds, and the list marked [`LegalBuf::truncated`]: for a list whose
    /// sets [`Self::put_subsets`] found too many (only Mvp). [`Subsets::Unencodable`] (nothing
    /// listed) when a set has no code.
    fn put_first_subsets(&mut self, kind: u8, team: u32, b: u32, eligible: u32, k: u32) -> Subsets {
        let first = self.buf.n;
        let first_set = self.buf.n_sets;
        let mut bits = [0u32; TEAM_SLOTS];
        let mut m = 0;
        for i in 0..TEAM_SLOTS {
            if eligible & 1 << i != 0 {
                bits[m] = 1 << i;
                m += 1;
            }
        }
        let low = eligible >> PLAYER_BITS == 0;
        let end = 1u64 << m;
        let mut comb: u64 = (1 << k) - 1;
        while comb < end && self.buf.n < CAP {
            let mut mask = 0;
            for (j, bit) in bits.iter().enumerate().take(m) {
                if comb & 1 << j != 0 {
                    mask |= bit;
                }
            }
            let code = if low {
                Some(players_form(kind, team, b, mask))
            } else {
                players_code(kind, team, b, mask).or_else(|| self.buf.indexed(kind, team, b, mask))
            };
            let Some(c) = code else {
                self.buf.n = first;
                self.buf.n_sets = first_set;
                return Subsets::Unencodable;
            };
            self.buf.push(c);
            let c = comb & comb.wrapping_neg();
            let r = comb + c;
            comb = (((r ^ comb) >> 2) >> c.trailing_zeros()) | r;
        }
        self.buf.truncated = true;
        Subsets::Listed
    }

    /// Lists the player-list answers of `kind` naming a subset of `eligible` (a bit a slot of
    /// team `team`, all [`TEAM_SLOTS`]): every subset, or those of `size` players.
    /// [`Subsets::Full`] when the subsets do not fit in the buffer, [`Subsets::Unencodable`]
    /// when one of them has no code ([`players_code`]); nothing is listed then.
    fn put_subsets(&mut self, kind: u8, team: u32, b: u32, eligible: u32, size: Option<u32>) -> Subsets {
        let n = eligible.count_ones();
        let count: u64 = match size {
            None => 1u64 << n,
            Some(k) => binomial(n as u64, k as u64),
        };
        if count > (CAP - self.buf.n) as u64 {
            return Subsets::Full;
        }
        // The low form holds every subset of the first PLAYER_BITS slots (the common case: one
        // test a code); past them a subset may have no code.
        let low = eligible >> PLAYER_BITS == 0;
        // (m37 r22) The eligible players a run of slots from the first (a team's players with
        // none left out, the common case): a combination over the positions is the set itself.
        // Written straight into the buffer (the count fits: checked above), in the same order.
        if low && eligible & eligible.wrapping_add(1) == 0 {
            let codes = &mut self.buf.codes;
            let mut j = self.buf.n;
            match size {
                None => {
                    for comb in 0..(1u32 << n) {
                        codes[j] = players_form(kind, team, b, comb);
                        j += 1;
                    }
                }
                Some(0) => {
                    codes[j] = players_form(kind, team, b, 0);
                    j += 1;
                }
                Some(k) => {
                    let end = 1u64 << n;
                    let mut comb: u64 = (1 << k) - 1;
                    while comb < end {
                        codes[j] = players_form(kind, team, b, comb as u32);
                        j += 1;
                        let c = comb & comb.wrapping_neg();
                        let r = comb + c;
                        comb = (((r ^ comb) >> 2) >> c.trailing_zeros()) | r;
                    }
                }
            }
            self.buf.n = j;
            return Subsets::Listed;
        }
        let first = self.buf.n;
        let first_set = self.buf.n_sets;
        // The eligible bits in order; subsets over their positions.
        let mut bits = [0u32; TEAM_SLOTS];
        let mut m = 0;
        for i in 0..TEAM_SLOTS {
            if eligible & 1 << i != 0 {
                bits[m] = 1 << i;
                m += 1;
            }
        }
        // The mask of a combination over the positions, a byte of the combination at a time:
        // `table[k][b]` holds the bits of positions 8k..8k+7 that `b` selects.
        // (Built for the long lists only; a short one reads the unused zero rows.)
        let mut table = [[0u32; 256]; 4];
        for (k, t) in table.iter_mut().enumerate() {
            if 8 * k >= m || count <= 32 {
                break;
            }
            for b in 1..256usize {
                let low = b & b.wrapping_neg();
                let j = 8 * k + low.trailing_zeros() as usize;
                t[b] = t[b & (b - 1)] | if j < m { bits[j] } else { 0 };
            }
        }
        let spread = |comb: u32| {
            if count > 32 {
                return table[0][(comb & 0xff) as usize]
                    | table[1][(comb >> 8 & 0xff) as usize]
                    | table[2][(comb >> 16 & 0xff) as usize]
                    | table[3][(comb >> 24) as usize];
            }
            let mut mask = 0;
            for (j, bit) in bits.iter().enumerate().take(m) {
                if comb & 1 << j != 0 {
                    mask |= bit;
                }
            }
            mask
        };
        let mut ok = true;
        let mut put = |l: &mut Self, mask: u32| {
            if low {
                l.put(players_form(kind, team, b, mask));
            } else {
                // (12-29) A set no plain form holds gets the indexed form.
                match players_code(kind, team, b, mask).or_else(|| l.buf.indexed(kind, team, b, mask)) {
                    Some(c) => l.put(c),
                    None => ok = false,
                }
            }
        };
        match size {
            None => {
                // (n <= 14 here: 2^n fits in CAP.)
                for comb in 0..(1u32 << n) {
                    put(self, spread(comb));
                }
            }
            Some(0) => put(self, 0),
            Some(k) => {
                // Gosper: the k-bit combinations over n positions in increasing order.
                let end = 1u64 << n;
                let mut comb: u64 = (1 << k) - 1;
                while comb < end {
                    put(self, spread(comb as u32));
                    let c = comb & comb.wrapping_neg();
                    let r = comb + c;
                    // (m37 r22) `c` is a power of two: the division of Gosper's step is a
                    // shift by its exponent (the same quotient, without the divider).
                    comb = (((r ^ comb) >> 2) >> c.trailing_zeros()) | r;
                }
            }
        }
        if !ok {
            self.buf.n = first;
            self.buf.n_sets = first_set;
            return Subsets::Unencodable;
        }
        Subsets::Listed
    }

    /// PLACE_PLAYER of `slot` to each of `squares` (the square fields, [`free_half_squares`]),
    /// in their order. Past [`CAP`] the codes that fit are listed and the list overflows, as
    /// one push at a time does.
    #[inline]
    fn put_placements(&mut self, slot: Slot, squares: &[u32]) {
        let base = slot_form(act::PLACE_PLAYER, slot as u32, 0, 0);
        let room = CAP - self.buf.n;
        let n = squares.len().min(room);
        let out = &mut self.buf.codes[self.buf.n..self.buf.n + n];
        for (o, &sq) in out.iter_mut().zip(squares) {
            *o = base | sq << 9;
        }
        self.buf.n += n;
        if n < squares.len() {
            self.overflow = true;
        }
    }

    /// Keeps of the codes listed from `first` on those a trial accepts.
    fn filter_from(&mut self, first: usize) {
        let mut kept = first;
        for i in first..self.buf.n {
            let c = self.buf.codes[i];
            let a = decode(c, self.buf);
            self.buf.trials += 1;
            match trial(self.m, self.ctx, a, self.s) {
                Trial::Accepted => {
                    self.buf.codes[kept] = c;
                    kept += 1;
                }
                Trial::Unported => self.buf.unported += 1,
                Trial::Refused => {}
            }
        }
        self.buf.n = kept;
    }

    /// (m37 r19) [`Lister::filter_from`] for a jumping player's routes while trials stop at
    /// their first die ([`Scratch::early`] with [`settled_at_first_die`]): one trial a jump
    /// square. Every route starts with the jump, whose roll (or the rush before it) is the
    /// route's first die, at its first square; up to that die the Move sequence has read the
    /// first square only, and a trial stopped there is accepted, so the routes of one jump
    /// square share the verdict ([`Lister::put_alike`]: debug builds try each; the oracle
    /// never comes here).
    fn filter_jumps_from(&mut self, first: usize) {
        let mut seen = [(Coord::NONE, Trial::Refused); 32];
        let mut n_seen = 0;
        let mut kept = first;
        for i in first..self.buf.n {
            let c = self.buf.codes[i];
            let a = decode(c, self.buf);
            let jump = a.path.as_slice().first().copied().unwrap_or(Coord::NONE);
            let known = seen[..n_seen].iter().find(|(sq, _)| *sq == jump).map(|&(_, t)| t);
            let t = match known {
                Some(t) => {
                    #[cfg(debug_assertions)]
                    {
                        let own = trial(self.m, self.ctx, a, self.s);
                        debug_assert_eq!(own, t, "a jump route read alike differs: {:?}", a);
                    }
                    t
                }
                None => {
                    self.buf.trials += 1;
                    let t = trial(self.m, self.ctx, a, self.s);
                    if n_seen < seen.len() {
                        seen[n_seen] = (jump, t);
                        n_seen += 1;
                    }
                    t
                }
            };
            match t {
                Trial::Accepted => {
                    self.buf.codes[kept] = c;
                    kept += 1;
                }
                Trial::Unported => self.buf.unported += 1,
                Trial::Refused => {}
            }
        }
        self.buf.n = kept;
    }

    /// [`Lister::filter_from`] for the KICKOFF_CHOICE player sets of the regular (not Solid
    /// Defence) turn mode. `apply_kickoff_result::command` reads a set only as: empty or not,
    /// its `selected_word` (none: unported) and, for a Solid Defence, its size against
    /// `allowed` (more: unported); every other effect of a set is the same for every set of its
    /// class (the chosen players boxed, or the others' activation taken). So one trial per
    /// class (empty, a valid non-empty set) stands for every set of that class
    /// ([`Lister::put_alike`]: debug builds and the oracle try every set itself). `class`: the
    /// verdicts known already (m37 r22: the player choices the step reads alike), filled here.
    fn filter_kickoff_sets(&mut self, first: usize, elig: u32, allowed: i32, solid: bool, class: &mut [Option<Trial>; 2]) {
        use crate::steps::kickoff::apply_kickoff_result::{chosen_bits, selected_word};
        let mut kept = first;
        // (m37 r22) With both verdicts known, the eligible players in the low form of the code
        // (`players_form`: the set is the code's low bits) and at most 16 of them (every set has
        // a `selected_word`), and for a Solid Defence no set larger than `allowed` (the caller
        // lists sizes up to `min(allowed, eligible)`): every set is valid, and its class is
        // whether it names a player. Kept by the class alone, without decoding (debug builds
        // decode and check each below).
        if !cfg!(debug_assertions) && elig >> PLAYER_BITS == 0 && elig.count_ones() <= 16 {
            if let [Some(t0), Some(t1)] = *class {
                for i in first..self.buf.n {
                    let c = self.buf.codes[i];
                    let t = if c & 0xfffff == 0 { t0 } else { t1 };
                    match t {
                        Trial::Accepted => {
                            self.buf.codes[kept] = c;
                            kept += 1;
                        }
                        Trial::Unported => self.buf.unported += 1,
                        Trial::Refused => {}
                    }
                }
                let _ = (allowed, solid);
                self.buf.n = kept;
                return;
            }
        }
        for i in first..self.buf.n {
            let c = self.buf.codes[i];
            let a = decode(c, self.buf);
            let chosen = chosen_bits(&self.ctx.pos, &a, elig);
            let valid = selected_word(elig, chosen).is_some() && !(solid && chosen.count_ones() as i32 > allowed);
            let t = if !valid {
                self.skip(a);
                self.buf.unported += 1;
                continue;
            } else {
                let k = (chosen != 0) as usize;
                match class[k] {
                    Some(t) => {
                        #[cfg(debug_assertions)]
                        {
                            let own = trial(self.m, self.ctx, a, self.s);
                            debug_assert_eq!(own, t, "a kick-off set read alike differs: {:?}", a);
                        }
                        t
                    }
                    None => {
                        self.buf.trials += 1;
                        let t = trial(self.m, self.ctx, a, self.s);
                        class[k] = Some(t);
                        t
                    }
                }
            };
            match t {
                Trial::Accepted => {
                    self.buf.codes[kept] = c;
                    kept += 1;
                }
                Trial::Unported => self.buf.unported += 1,
                Trial::Refused => {}
            }
        }
        self.buf.n = kept;
    }

    /// [`Lister::put_kind`] of a slot-form kind (ACTIVATE, ACTIVATE_BLOCK, ACTIVATE_WITH_TARGET:
    /// a player on the pitch in `slot`, `sq` and `arg` its other fields), the code written
    /// directly (debug builds check it against [`encode`]).
    #[inline(always)]
    fn put_slot(&mut self, kind: u8, slot: Slot, sq: u32, arg: u32, a: i16, b: i16) {
        let c = slot_form(kind, slot as u32, sq, arg);
        debug_assert_eq!(Some(c), encode(&Action::new(kind, a, b)), "put_slot {kind} {a} {b}");
        let _ = (a, b);
        self.put(c);
    }

    /// Lists `kind(a, b)` without a trial.
    #[inline]
    fn put_kind(&mut self, kind: u8, a: i16, b: i16) {
        if let Some(c) = encode(&Action::new(kind, a, b)) {
            self.put(c);
        }
    }
    /// Lists `a` when the step takes it.
    fn try_(&mut self, a: Action) -> Trial {
        let Some(c) = encode(&a) else { return Trial::Refused };
        self.buf.trials += 1;
        let t = trial(self.m, self.ctx, a, self.s);
        match t {
            Trial::Accepted => {
                if !self.buf.push(c) {
                    self.overflow = true;
                }
            }
            Trial::Refused => {}
            Trial::Unported => self.buf.unported += 1,
        }
        t
    }

    /// [`Lister::try_`] for a team-mate throw's square in range by [`trial_from_throw`] (its
    /// band's run up to the throw, `snap`); debug builds check it against the whole trial.
    fn take_from_throw(&mut self, a: Action, snap: &(Machine<Action>, Ctx<D>), c: Coord) -> (Trial, bool) {
        let Some(code) = encode(&a) else { return (Trial::Refused, false) };
        self.buf.trials += 1;
        let (t, before) = trial_from_throw(self.m, self.ctx, snap, c, self.s);
        #[cfg(debug_assertions)]
        {
            let own = trial(self.m, self.ctx, a, self.s);
            debug_assert_eq!(own, t, "a team-mate throw from its band's snapshot differs: {:?}", a);
        }
        match t {
            Trial::Accepted => {
                if !self.buf.push(code) {
                    self.overflow = true;
                }
            }
            Trial::Refused => {}
            Trial::Unported => self.buf.unported += 1,
        }
        (t, before)
    }

    /// [`Lister::try_`] for a team-mate throw's square, and whether the trial stopped at a
    /// decision before the throw was made: StepThrowTeamMate waits (its re-roll offer) or is
    /// still on the stack below the waiting step.
    fn try_before_throw(&mut self, a: Action) -> (Trial, bool) {
        let Some(c) = encode(&a) else { return (Trial::Refused, false) };
        self.buf.trials += 1;
        let (t, before) = trial_and(self.m, self.ctx, a, self.s, before_throw);
        match t {
            Trial::Accepted => {
                if !self.buf.push(c) {
                    self.overflow = true;
                }
            }
            Trial::Refused => {}
            Trial::Unported => self.buf.unported += 1,
        }
        (t, before)
    }

    fn try_kind(&mut self, kind: u8, a: i16, b: i16) -> Trial {
        self.try_(Action::new(kind, a, b))
    }

    /// The wizard's spells (StepWizard). (12-30) Direct, they are read alike: the step waits in
    /// the WIZARD turn mode with no spell set (steps/wizard.rs `execute`), and a spell of the
    /// range on a pitch square sets SPELL and a TARGET that is never none, so `execute` always
    /// ends the step (the cast, or nothing for Lightning or a spent wizard; Java mixed
    /// StepWizard :106-118 sets spell and target, :139 then casts). One trial; debug builds and
    /// the oracle try each. (Out of line: `legal`'s frame stays small for nested trials.)
    #[inline(never)]
    fn wizard_spells(&mut self) {
        let mut first = None;
        for spell in crate::seqs::special_effect_key::LIGHTNING..=crate::seqs::special_effect_key::ZAP {
            for i in 0..SQUARES {
                let b = Coord::from_index(i).pack();
                match first {
                    Some(t) if self.direct => self.put_alike(Action::new(act::WIZARD_SPELL, spell as i16, b), t),
                    _ => first = Some(self.try_kind(act::WIZARD_SPELL, spell as i16, b)),
                }
            }
        }
    }

    /// Lists `a` when `t` is accepted, without a trial: `t` is the trial of another command
    /// the waiting step reads alike (the step's code gives both one outcome; the oracle and
    /// debug builds try `a` itself: debug builds assert the two agree).
    #[inline]
    fn put_alike(&mut self, a: Action, t: Trial) {
        #[cfg(debug_assertions)]
        {
            let own = trial(self.m, self.ctx, a, self.s);
            debug_assert_eq!(own, t, "a command read alike differs: {:?} at {:?}", a, self.step);
        }
        if t == Trial::Accepted {
            if let Some(c) = encode(&a) {
                self.put(c);
            }
        }
    }

    /// `a` without a trial when `known` holds the outcome of a command the step reads alike,
    /// else tried (and its outcome kept in `known` for the next).
    #[inline]
    fn try_alike(&mut self, a: Action, known: &mut Option<Trial>) {
        match *known {
            Some(t) => self.put_alike(a, t),
            None => *known = Some(self.try_(a)),
        }
    }

    /// Leaves `a` out without a trial: the step's code turns it away or does not play it
    /// (debug builds try it and assert it is not accepted).
    #[inline]
    fn skip(&mut self, a: Action) {
        #[cfg(debug_assertions)]
        {
            let own = trial(self.m, self.ctx, a, self.s);
            debug_assert!(own != Trial::Accepted, "a command left out is accepted: {:?} at {:?}", a, self.step);
        }
        let _ = a;
    }

    /// [`Lister::skill_uses`] where `alike(skill, answer)` marks the answers the step reads
    /// without the skill they name: those of one answer share one trial.
    fn skill_uses_by(&mut self, alike: fn(SkillId, i16) -> bool) {
        let mut group: [Option<Trial>; 2] = [None, None];
        let mut seen = SkillSet([0; 4]);
        for slot in self.about() {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for s in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {
                for answer in 0..2i16 {
                    let a = Action::new(act::USE_SKILL, answer, s as i16);
                    if alike(s, answer) {
                        let mut known = group[answer as usize];
                        self.try_alike(a, &mut known);
                        group[answer as usize] = known;
                    } else {
                        self.try_(a);
                    }
                }
            }
        }
    }

    /// [`Lister::rerolls`] at StepBlockRoll: `steps::command` hands an accept that names its
    /// source back as unported there (StepBlockRoll reads the name itself), so only the
    /// decline and the bare accept are tried.
    fn rerolls_block_roll(&mut self, e: &crate::stack::Entry) {
        use crate::reroll::named;
        // (m37 r22, class d) The decline: `block_roll::command` clears the source and writes
        // the declined half (`declined_half`), changing only the entry, and waits (unported when
        // the half is not decided). Refused when the entry stays as it was (the trial's
        // compare), else accepted; listed by that entry (`put_alike`: debug builds and the
        // oracle try it).
        {
            use crate::steps::block_roll::{declined_half, half_of, set_half, set_source, source, src, STATE};
            let held = source(e.p[STATE]) != src::NONE;
            let mut probe = *e;
            set_source(&mut probe.p[STATE], src::NONE);
            match declined_half(&self.ctx.pos, e, half_of(e), held) {
                Some(h) => {
                    set_half(&mut probe, h);
                    let t = if probe == *e { Trial::Refused } else { Trial::Accepted };
                    self.put_alike(Action::new(act::DECLINE_RE_ROLL, 0, 0), t);
                }
                None => {
                    self.try_kind(act::DECLINE_RE_ROLL, 0, 0);
                }
            }
        }
        self.try_kind(act::USE_RE_ROLL, 0, 0);
        for n in [named::TEAM_RE_ROLL, named::DRIVE_BONUS, named::TEAM_MASCOT, named::PRO_ALONE, named::COMPOSED | named::PRO | named::PART_TEAM] {
            self.skip(Action::new(act::USE_RE_ROLL, n as i16, 0));
        }
        let mut seen = SkillSet([0; 4]);
        for slot in self.about() {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for s in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {
                self.skip(Action::new(act::USE_RE_ROLL, named::skill(s) as i16, 0));
            }
        }
    }

    fn pos(&self) -> &Position {
        &self.ctx.pos
    }

    /// END_PLAYER_ACTION, END_TURN.
    fn ends(&mut self) {
        self.try_kind(act::END_PLAYER_ACTION, 0, 0);
        self.try_kind(act::END_TURN, 0, 0);
    }

    /// (12-30, accepted_codes) A blitzer waiting at StepInitMoving: the client is in its BLITZ
    /// state (`BlitzLogicModule`), which sends CLIENT_BLITZ_MOVE (:77) and, before the block,
    /// CLIENT_BLOCK on the selected target (`BlockLogicExtension.isBlockable` :202-208);
    /// bb2025 StepInitMoving takes both (:147-160, :176-190). Tried.
    fn blitz_at_init_moving(&mut self) {
        let pos = self.pos();
        let slot = pos.acting.slot;
        let action = pos.acting.action;
        let putrid = action == Some(PlayerAction::PutridRegurgitationBlitz);
        if slot == NO_SLOT || !(matches!(action, Some(PlayerAction::BlitzMove) | Some(PlayerAction::KickEmBlitz)) || putrid) {
            return;
        }
        // Every route is tried: at this wait StepInitMoving takes the path itself (its trim and
        // the move steps after it), which the search does not read (self-play goblin mirror
        // 992568: an untried route was refused). The wait is rare.
        // (c13d) The routes are the MOVE listing's (`moves(MOVE, false)` ran before, the same
        // first steps, so the same search: the table is not rebuilt, and the MOVE codes still
        // decode to their paths; a second search with other first steps rebuilt it, star:
        // 4390 decisions with MOVE codes decoding wrong).
        let first = self.buf.n;
        self.moves(act::BLITZ_MOVE, false);
        if self.overflow {
            return;
        }
        // (12-30) Direct, the blitz moves share the moves' verdict: StepInitMoving's
        // CLIENT_BLITZ_MOVE arm is its CLIENT_MOVE arm without the Blood Lust discard and the
        // pinned check (init_moving.rs :65-124; bb2025 StepInitMoving :147-160 against
        // :176-190). The direct arm runs without the discard flag, so for a blitzer that is not
        // pinned before moving the two arms read a path alike, and the routes are the MOVE
        // listing's (the same table), listed without a trial as those are. A pinned blitzer that
        // has not moved (MOVE ends his action, BLITZ_MOVE moves him) and the oracle try each.
        // Debug builds try every one and assert it is accepted.
        let pos = self.pos();
        let pinned_unmoved = !pos.acting.flag(crate::state::ap::HAS_MOVED) && pos.board.state(slot).is_some_and(|ps| ps.is_pinned());
        if self.direct && !pinned_unmoved && !pos.acting.flag(crate::state::ap::BLOOD_LUST_DISCARDS_MOVE_STACK) {
            #[cfg(debug_assertions)]
            for i in first..self.buf.n {
                let a = decode(self.buf.codes[i], self.buf);
                debug_assert_eq!(trial(self.m, self.ctx, a, self.s), Trial::Accepted, "a blitz move read as its move: {:?}", a);
            }
        } else {
            self.filter_from(first);
        }
        let pos = self.pos();
        if pos.acting.flag(crate::state::ap::HAS_BLOCKED) && !putrid {
            return;
        }
        let selected = pos.target.map_or(NO_SLOT, |t| t.selected);
        for t in 0..SLOTS as u8 {
            let pos = self.pos();
            if block_target(pos, slot, t) && (selected == NO_SLOT || selected == t) {
                self.try_kind(act::BLOCK, t as i16, 0);
            }
        }
    }

    /// The players a prompt can be about: the acting player, the defender, the thrower.
    fn about(&self) -> [Slot; 3] {
        let p = self.pos();
        [p.acting.slot, p.g.defender, p.g.thrower]
    }

    /// The answers to a re-roll offer: decline, the plain accept and every named source.
    fn rerolls(&mut self) {
        use crate::reroll::named;
        self.try_kind(act::DECLINE_RE_ROLL, 0, 0);
        self.try_kind(act::USE_RE_ROLL, 0, 0);
        for n in [named::TEAM_RE_ROLL, named::DRIVE_BONUS, named::TEAM_MASCOT, named::PRO_ALONE, named::COMPOSED | named::PRO | named::PART_TEAM] {
            self.try_kind(act::USE_RE_ROLL, n as i16, 0);
        }
        // The skill sources of the players the step can be about; at a catch also the catcher
        // (his single-die skill, Halfling Luck: star slice, 7 misses at 12-27).
        let mut seen = SkillSet([0; 4]);
        let [a, d, t] = self.about();
        // At a trap door the player who fell, who need be none of the three (his single-die
        // skill raises the offer, m33).
        let catcher = match self.m.current() {
            Some(e) if self.step == StepId::CatchScatterThrowIn && e.p[crate::steps::catch_scatter_throw_in::CATCHER] > 0 => {
                (e.p[crate::steps::catch_scatter_throw_in::CATCHER] - 1) as Slot
            }
            Some(e) if self.step == StepId::TrapDoor && e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK > 0 => {
                ((e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK) - 1) as Slot
            }
            // (m37 r10) At an interception the interceptor (his single-die skill, Thinking
            // Man's Troll, raises the offer: star oracle, 1 agent miss).
            Some(_) if self.step == StepId::Intercept => self.pos().g.interceptor,
            _ => NO_SLOT,
        };
        for slot in [a, d, t, catcher] {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for s in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {
                self.try_kind(act::USE_RE_ROLL, named::skill(s) as i16, 0);
            }
        }
    }

    /// The answers to a skill-use question: no and yes, for every skill of the players it can
    /// be about.
    fn skill_uses(&mut self) {
        let mut seen = SkillSet([0; 4]);
        for slot in self.about() {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for s in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {
                // (12-30) A cancelled canDropBall (My Ball): Fumblerooskie is not offered.
                if s == SkillId::Fumblerooskie && client_never_sends(self.pos(), &Action::new(act::USE_SKILL, 1, s as i16)) {
                    continue;
                }
                self.try_kind(act::USE_SKILL, 0, s as i16);
                self.try_kind(act::USE_SKILL, 1, s as i16);
            }
        }
        // A `canDropBall` skill of another name (Fumblerooski): the client's command names
        // Fumblerooskie, under the condition of `skill_uses_direct` (the acting player's
        // moving action at StepInitSelecting / StepInitMoving, the ball not dropped yet).
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        if matches!(self.step, StepId::InitSelecting | StepId::InitMoving)
            && !seen.has(SkillId::Fumblerooskie)
            && slot != NO_SLOT
            && (slot as usize) < SLOTS
            && offers_fumblerooskie(pos, slot)
            && fumblerooskie_drops(pos)
        {
            self.try_kind(act::USE_SKILL, 1, SkillId::Fumblerooskie as i16);
        }
    }

    /// The skill-use answers for every skill any player on the pitch has (for the prompts
    /// about a player [`Lister::about`] does not name: the thrown player, the ball's).
    fn skill_uses_all(&mut self) {
        let mut seen = SkillSet([0; 4]);
        for slot in 0..SLOTS as u8 {
            if !on_pitch(self.pos(), slot) {
                continue;
            }
            for s in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {
                // (12-30) A cancelled canDropBall (My Ball): Fumblerooskie is not offered.
                if s == SkillId::Fumblerooskie && client_never_sends(self.pos(), &Action::new(act::USE_SKILL, 1, s as i16)) {
                    continue;
                }
                self.try_kind(act::USE_SKILL, 0, s as i16);
                self.try_kind(act::USE_SKILL, 1, s as i16);
            }
        }
    }

    /// [`Lister::skill_uses_all`] for a step whose command reads the answer of USE_SKILL and
    /// not the skill it names: the answer is tried once (naming the first skill), and when it
    /// is taken every skill's form of it is listed.
    fn skill_uses_any_name(&mut self) {
        let mut seen = SkillSet([0; 4]);
        for slot in 0..SLOTS as u8 {
            if on_pitch(self.pos(), slot) {
                for _ in new_skills(&mut seen, self.pos().players[slot as usize].skills()) {}
            }
        }
        let Some(first) = SkillBits(seen, 0).next() else { return };
        for answer in 0..2 {
            let before = self.buf.n;
            self.try_kind(act::USE_SKILL, answer, first as i16);
            if self.buf.n == before {
                continue;
            }
            for s in SkillBits(seen, 0).skip(1) {
                self.put_kind(act::USE_SKILL, answer, s as i16);
            }
        }
    }

    /// A yes/no answer of `kind` (`a` 0 or 1).
    fn yes_no(&mut self, kind: u8) {
        self.try_kind(kind, 0, 0);
        self.try_kind(kind, 1, 0);
    }

    /// `kind` naming each player on the pitch (`a`).
    fn players(&mut self, kind: u8) {
        for slot in 0..SLOTS as u8 {
            if on_pitch(self.pos(), slot) {
                self.try_kind(kind, slot as i16, 0);
            }
        }
    }

    /// `kind` naming each pitch square (`a`, packed).
    fn squares(&mut self, kind: u8) {
        for i in 0..SQUARES {
            self.try_kind(kind, Coord::from_index(i).pack(), 0);
        }
    }

    /// `kind` naming each pitch square within `r` steps of `c`.
    fn squares_near(&mut self, kind: u8, c: Coord, r: i8) {
        if !c.is_on_pitch() {
            return;
        }
        for dx in -r..=r {
            for dy in -r..=r {
                let t = c.add(dx, dy);
                if t.is_on_pitch() && t != c {
                    self.try_kind(kind, t.pack(), 0);
                }
            }
        }
    }

    /// PUSH_TO of StepPushback naming `t`, the free squares by class (m37, direct arm).
    /// `pushback::command` reads a free pitch square that is not `from` (the pushed player's)
    /// only through `push_player`: whether the ball is moving and lies there (`on_ball`, the
    /// class), the ball at rest on `from` going along, and `update_move_squares` (total). Then
    /// the pops of the stack (their squares are the stack's), the parameters (the player ids
    /// and `on_ball`), Apothecary in crowd-push mode and StepFollowup, whose way to a wait
    /// (the Fend, Taunt or follow-up dialog) reads the attacker, the defender's skills and
    /// state and its own fields, never a square. So when a class's trial stops at
    /// StepFollowup without a die, every square of the class stops there too (accepted: a
    /// player moved). Other trials (no class verdict yet, an occupied square, `from`) are run;
    /// debug builds and the oracle try every square itself.
    fn push_square(&mut self, t: Coord, from: Option<Coord>, class: &mut [Option<Trial>; 2]) {
        let a = Action::new(act::PUSH_TO, t.pack(), 0);
        let pos = &self.ctx.pos;
        let free = self.direct && from.is_some_and(|f| f != t) && t.is_on_pitch() && pos.board.player_at(t) == NO_SLOT;
        if !free {
            self.try_(a);
            return;
        }
        let k = (pos.g.ball_moving && pos.g.ball == t) as usize;
        if let Some(known) = class[k] {
            self.put_alike(a, known);
            return;
        }
        let Some(code) = encode(&a) else { return };
        let rolled = self.s.rolled;
        self.buf.trials += 1;
        let (tr, at_followup) = trial_and(self.m, self.ctx, a, self.s, |m2| m2.current().is_some_and(|e| e.step == StepId::Followup));
        match tr {
            Trial::Accepted => {
                if !self.buf.push(code) {
                    self.overflow = true;
                }
            }
            Trial::Refused => {}
            Trial::Unported => self.buf.unported += 1,
        }
        if at_followup && self.s.rolled == rolled && tr == Trial::Accepted {
            class[k] = Some(tr);
        }
    }

    /// The move codes of the acting player (`kind` MOVE or BLITZ_MOVE). The first steps the
    /// step takes are found first: at StepInitMoving in a regular turn the move squares it
    /// computes (`moves::update_move_squares`; a rooted or held player has none), elsewhere
    /// (`check`, a declared player at StepInitSelecting) one trial of each one-square path.
    /// The search then starts with those steps only.
    fn moves(&mut self, kind: u8, check: bool) {
        let slot = self.pos().acting.slot;
        if slot == NO_SLOT || !on_pitch(self.pos(), slot) {
            return;
        }
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let from = pos.board.coord(slot);
        let regular = matches!(pos.g.turn_mode, crate::enums::TurnMode::Regular | crate::enums::TurnMode::Blitz);
        // A jumping player's move is one jump: a one-step path to a square of the jump squares
        // the step computes (`moves::update_move_squares` with `jumping`), its probability the
        // jump roll's (and a rush's).
        if regular && pos.acting.flag(crate::state::ap::JUMPING) {
            let mut squares = *pos;
            if crate::moves::update_move_squares(&mut squares, true).is_err() {
                return;
            }
            let mut targets = [(Coord::NONE, 0.0f64); 32];
            let mut n = 0;
            let p = |min: u8| if min == 0 { 1.0 } else { (7.0 - min as f64).clamp(1.0, 6.0) / 6.0 };
            for m in squares.move_squares.as_slice() {
                if n < targets.len() {
                    targets[n] = (m.c, p(m.dodge) * p(m.gfi));
                    n += 1;
                }
            }
            // The jump, then ordinary steps (the agents' paths go on after the jump). Every
            // route is tried: the jump's cost and the steps after it are not read directly.
            self.buf.routes.through_ball = true;
            self.buf.routes.jump_search(pos, &targets[..n]);
            self.searched = None;
            self.route_block = None;
            let first = self.buf.n;
            for sq in 0..SQUARES {
                let mut at = self.buf.routes.first(sq);
                while let Some(i) = at {
                    let (steps, next) = self.buf.routes.cell(i);
                    if !self.buf.push(slot_form(kind, slot as u32, sq as u32, steps as u32)) {
                        self.overflow = true;
                        return;
                    }
                    at = next;
                }
            }
            if self.direct && self.s.early && settled_at_first_die() {
                self.filter_jumps_from(first);
            } else {
                self.filter_from(first);
            }
            return;
        }
        let mut ok = [true; 8];
        // No move squares (a blood-lusting vampire, skill set probe): the first steps are tried.
        let mut try_first = check && !self.direct;
        if regular && !check {
            let mut squares = *pos;
            if crate::moves::update_move_squares(&mut squares, false).is_ok() {
                for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                    let t = from.add(dx, dy);
                    ok[d] = squares.move_squares.as_slice().iter().any(|m| m.c == t);
                }
                try_first = !ok.contains(&true);
            }
        } else if check && self.direct {
            // A declared player's path is dispatched as it is (the Move sequence takes it): its
            // first step is any free square next to him.
            for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                let t = from.add(dx, dy);
                ok[d] = t.is_on_pitch() && pos.board.player_at(t) == NO_SLOT;
            }
        }
        if try_first {
            for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                let t = from.add(dx, dy);
                if !t.is_on_pitch() || pos.board.player_at(t) != NO_SLOT {
                    ok[d] = false;
                    continue;
                }
                let mut a = Action::new(kind, 0, 0);
                a.path = crate::geom::Path::from_slice(&[t]).unwrap_or(crate::geom::Path::EMPTY);
                self.buf.trials += 1;
                let tr = trial(self.m, self.ctx, a, self.s);
                if tr == Trial::Unported {
                    self.buf.unported += 1;
                }
                ok[d] = tr == Trial::Accepted;
            }
        }
        if !ok.contains(&true) {
            return;
        }
        // MOVE and BLITZ_MOVE of one player share the table when their first steps agree.
        if self.searched != Some(ok) {
            // (12-30) One route table per list: a route code is a square and a length read
            // through it, so a search after route codes were listed would leave them decoding
            // through the new table (the c13c blitzer bug: star 4390 decisions).
            debug_assert!(
                !self.buf.as_slice().iter().any(|&c| matches!(form(kind_of(c)), Form::Route)),
                "a second route search after route codes were listed, at {:?}",
                self.step
            );
            self.buf.routes.through_ball = true;
            self.buf.routes.search_with(pos, ok);
            self.searched = Some(ok);
            self.route_block = None;
        }
        let first = self.buf.n;
        // The table's codes were listed for the other kind already (regular turn, nothing
        // filtered since): the same squares and lengths with this kind.
        if let Some((at, len)) = self.route_block.filter(|&(at, len)| regular && at + len <= self.buf.n) {
            if self.buf.n + len > CAP {
                self.overflow = true;
                return;
            }
            let kind_bits = (kind as u32) << 24;
            self.buf.codes.copy_within(at..at + len, first);
            for c in &mut self.buf.codes[first..first + len] {
                *c = *c & 0x00ff_ffff | kind_bits;
            }
            self.buf.n += len;
            return;
        }
        for sq in 0..SQUARES {
            let mut at = self.buf.routes.first(sq);
            while let Some(i) = at {
                let (steps, next) = self.buf.routes.cell(i);
                if !self.buf.push(slot_form(kind, slot as u32, sq as u32, steps as u32)) {
                    self.overflow = true;
                    return;
                }
                at = next;
            }
        }
        if regular {
            self.route_block = Some((first, self.buf.n - first));
        }
        // Outside a regular or blitz turn (a pass-block move, a kick-off return) the steps cap
        // the move further than the search: every route is tried by the oracle.
        //
        // (12-30) Direct, the route's first step decides, one trial per first step. The path is
        // cut by `trim_unsafe_move_stack` (moves.rs :126-165, Java
        // UtilServerPlayerMove.trimUnsafeMoveStack: no rush in these modes, cut at a dodge or a
        // gap), which keeps the first square; StepInitMoving moves the player onto it when it is
        // a move square (`update_move_squares`: has_move_left's 3-square cap, moves.rs :74-81,
        // Java UtilPlayer.hasMoveLeft; the pass-block distance :934-936; the kick-off-return
        // half rule :928-933) and the code changes the game; when it is not, the Move sequence
        // ends at once (init_moving.rs :304-308), the same for every route through that first
        // square. So the routes of one first square share its verdict. A jumping player's
        // routes (a jump first) are all tried.
        if !regular {
            self.capped_routes(first, from, pos.acting.flag(crate::state::ap::JUMPING));
        }
    }

    /// The routes pushed since `first` outside a regular or blitz turn, tried (see `moves`):
    /// direct and not jumping, the routes of one first step share its trial (debug builds try
    /// each and assert the two agree).
    #[inline(never)]
    fn capped_routes(&mut self, first: usize, from: Coord, jumping: bool) {
        {
            let shared = self.direct && !jumping;
            let mut verdict: [Option<Trial>; 8] = [None; 8];
            let mut kept = first;
            for i in first..self.buf.n {
                let c = self.buf.codes[i];
                let a = decode(c, self.buf);
                let dir = a.path.as_slice().first().and_then(|t| routes::DIRS.iter().position(|&(dx, dy)| from.add(dx, dy) == *t));
                let known = if shared { dir.and_then(|d| verdict[d]) } else { None };
                let tr = match known {
                    Some(t) => {
                        #[cfg(debug_assertions)]
                        {
                            let own = trial(self.m, self.ctx, a, self.s);
                            debug_assert_eq!(own, t, "a route read by its first step differs: {:?}", a);
                        }
                        t
                    }
                    None => {
                        self.buf.trials += 1;
                        let t = trial(self.m, self.ctx, a, self.s);
                        if shared {
                            if let Some(d) = dir {
                                verdict[d] = Some(t);
                            }
                        }
                        t
                    }
                };
                match tr {
                    Trial::Accepted => {
                        self.buf.codes[kept] = c;
                        kept += 1;
                    }
                    Trial::Unported => self.buf.unported += 1,
                    Trial::Refused => {}
                }
            }
            self.buf.n = kept;
        }
    }

    /// The declarations of every player of the active team.
    fn activations(&mut self) {
        // (A kick-off return, rare, is tried: whether a declaration that ends at once ends the
        // turn there depends on more than the direct rules read.)
        if self.direct && self.pos().target.is_none() && self.pos().g.turn_mode != crate::enums::TurnMode::KickoffReturn {
            self.activations_direct();
        } else {
            self.activations_trial();
        }
    }

    /// [`Lister::activations`] without trials, by StepInitSelecting's arms (no target
    /// selection): a player is selectable when he is on the active team, active and not the
    /// mover a dump-off interrupted, and a declaration is taken when `limits::allows` it. Every
    /// declaration of [`DECLARABLE`] then has a ported arm but the FOUL, which is taken with its
    /// target (a player of the other team on the pitch that is not standing).
    fn activations_direct(&mut self) {
        let ctx = self.ctx;
        let pos = &ctx.pos;
        // (Above the selection sequence's EndSelecting only: the fresh sequence it pushes runs
        // on top of what lies below it.)
        let es = self.m.stack.entries();
        let seq = es.iter().rposition(|e| e.step == StepId::EndSelecting).map_or(es, |i| &es[i + 1..]);
        let stale_scatter = seq.iter().any(|e| e.step == StepId::CatchScatterThrowIn && e.phase != 0);
        // The players on the pitch (the target loops below walk these bits only; the
        // predicates they call are the same).
        let on = on_pitch_mask(pos);
        let move_only = move_only_turn(pos);
        // The standing players on the pitch ([`composite_target`]'s `standing`, read once).
        let standing_on = {
            let mut bits = on;
            let mut out = 0u64;
            while bits != 0 {
                let t = bits.trailing_zeros() as u8;
                bits &= bits - 1;
                if pos.board.state(t).is_some_and(|s| s.is_standing()) {
                    out |= 1 << t;
                }
            }
            out
        };
        // The declarations the turn's limits allow a player who is not acting (read once).
        let team_allowed = declarable_mask(pos, NO_SLOT, move_only);
        // The players on the pitch of the team that is not playing who can be blocked.
        let blockable_idle = {
            let idle = if pos.g.home_playing { !((1u64 << TEAM_SLOTS) - 1) } else { (1u64 << TEAM_SLOTS) - 1 };
            let mut bits = on & idle;
            let mut out = 0u64;
            while bits != 0 {
                let t = bits.trailing_zeros() as u8;
                bits &= bits - 1;
                if pos.board.state(t).is_some_and(|s| s.can_be_blocked()) {
                    out |= 1 << t;
                }
            }
            out
        };
        // (`on_pitch` holds for the bits of `on` only: the other slots are skipped.)
        let mut on_left = on;
        while on_left != 0 {
            let slot = on_left.trailing_zeros() as u8;
            on_left &= on_left - 1;
            if !pos.is_active_team(slot)
                || !pos.board.state(slot).is_some_and(|s| s.is_active())
                || crate::init_selecting::interrupted_by_dump_off(pos, slot)
            {
                continue;
            }
            // With a player declared, any other declaration changes the acting player (taken);
            // with none, a declaration that is given up at once leaves the position as it was.
            // A CatchScatterThrowIn of the selection sequence with a phase left from an earlier
            // run (a blitz target selection given up): a declaration given up at once ends the
            // sequence, whose fresh copy has it cleared, so it changes the machine.
            // A player who holds a Wisdom of the White Dwarf enhancement while nobody acts: a
            // declaration given up at once takes it away (`cleanup_granted_skills_on_deselect`),
            // so it changes the table (round 5, star slice, 121 selections).
            let wisdom_holder = pos.players.wisdom().is_some_and(|w| w.slot == slot);
            let declared = pos.acting.slot != NO_SLOT || stale_scatter || wisdom_holder;
            let standing = pos.board.state(slot).is_some_and(|s| s.is_standing());
            // What a declaration given up at once still changes: the pass state every
            // declaration resets (a bombardier left from before); an enforced time-out, which
            // ends the turn at the step's `execute_step`.
            // (A pass block goes back to the selection; a kick-off return is tried, see
            // `activations`.)
            let pass_state = pos.g.original_bombardier != NO_SLOT || pos.g.throw_two_bombs.is_some() || pos.g.timeout_enforced;
            // The stalling check marks a carrier with an open path; the block and punt
            // sequences keep the mark, and StepStallingPlayer rolls for it up to turn 6.
            let staller = pos.g.options & crate::state::opt::ENABLE_STALLING_CHECK != 0
                && !pos.g.stalling
                && pos.turn[!pos.g.home_playing as usize].turn_nr <= 6
                && crate::select::has_ball(pos, slot)
                && crate::select::is_considered_stalling(pos, slot).unwrap_or(true);
            let others = on & !(1u64 << slot);
            let home_bits = (1u64 << TEAM_SLOTS) - 1;
            let mates = others & if is_home_slot(slot) { home_bits } else { !home_bits };
            // The others one step away and up to two ([`composite_target`]'s distance rules,
            // read once a player).
            let (near1, near2) = {
                let from = pos.board.coord(slot);
                let mut bits = others;
                let (mut n1, mut n2) = (0u64, 0u64);
                while bits != 0 {
                    let t = bits.trailing_zeros() as u8;
                    bits &= bits - 1;
                    let d = pos.board.coord(t).distance_in_steps(from);
                    if d == 1 {
                        n1 |= 1 << t;
                    }
                    if d <= 2 {
                        n2 |= 1 << t;
                    }
                }
                (n1, n2)
            };
            // `init_blocking::has_block_target` by the masks: a player of the team that is not
            // playing, next to him, who can be blocked.
            let target_near_v = near1 & blockable_idle != 0;
            debug_assert_eq!(target_near_v, crate::steps::init_blocking::has_block_target(pos, slot));
            let target_near = || target_near_v;
            // The declarations `limits::allows` lets him make: the team's set ([`declarable_mask`])
            // but for the acting player and a player with a second foul, whom `allows` reads
            // himself.
            let allowed = if slot == pos.acting.slot || pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                declarable_mask(pos, slot, move_only)
            } else {
                team_allowed
            };
            debug_assert_eq!(allowed, declarable_mask(pos, slot, move_only));
            // (12-30) The ball declarations the client's menu never offers him (My Ball, No
            // Hands, Unsteady, ...): [`client_prevented_decls`].
            let allowed = allowed & !client_prevented_decls(pos, slot);
            // (m37 r20) The skill declarations of a player without any of their skills list
            // nothing: left out without walking their arms.
            let mut left = if pos.players[slot as usize].skills().intersects(&SKILL_ONLY_SKILLS) { allowed } else { allowed & !SKILL_ONLY_DECL };
            // (m37 r20) With nobody declared, no pass state and no stalling mark, the throws
            // given up at once list nothing (their arm below takes `pass_state || stalling`)
            // unless they have a composite form: PASS, HAIL_MARY_PASS and HAND_OVER need the
            // ball on his square, the team-mate throws, the gaze and the keg their skill.
            if !declared && !pass_state && !pos.g.stalling {
                let p = &pos.players[slot as usize];
                let mut quiet = 0u64;
                if pos.g.ball != pos.board.coord(slot) {
                    quiet |= QUIET_BALL;
                }
                if !p.has_skill(SkillId::ThrowTeamMate) {
                    quiet |= decl_bit(PlayerAction::ThrowTeamMate);
                }
                if !p.has_skill(SkillId::KickTeamMate) {
                    quiet |= decl_bit(PlayerAction::KickTeamMate);
                }
                if !p.has_skill(SkillId::HypnoticGaze) {
                    quiet |= decl_bit(PlayerAction::Gaze);
                }
                if !p.has_skill(SkillId::BeerBarrelBash) {
                    quiet |= decl_bit(PlayerAction::ThrowKeg);
                }
                #[cfg(debug_assertions)]
                {
                    let mut out = left & quiet;
                    while out != 0 {
                        let a = DECLARABLE[out.trailing_zeros() as usize];
                        out &= out - 1;
                        debug_assert!(composite_side(pos, slot, a).is_none(), "quiet {:?} has a composite form", a);
                    }
                }
                left &= !quiet;
            }
            #[cfg(debug_assertions)]
            {
                // Each declaration left out reaches no arm below that lists: no composite form,
                // and the skill its bare form needs is not held.
                let mut out = allowed & !left;
                while out != 0 {
                    let a = DECLARABLE[out.trailing_zeros() as usize];
                    out &= out - 1;
                    let p = &pos.players[slot as usize];
                    debug_assert!(composite_side(pos, slot, a).is_none(), "skill-only {:?} has a composite form", a);
                    debug_assert!(a != PlayerAction::AllYouCanEat || !p.has_skill(SkillId::AllYouCanEat));
                    debug_assert!(skill_action_skill(a).is_none_or(|s| !has_action_skill(p, a, s)), "skill-only {:?} held", a);
                }
            }
            while left != 0 {
                let a = DECLARABLE[left.trailing_zeros() as usize];
                left &= left - 1;
                // (m37 r7) The Hail Mary pass is offered to a player who can pass to any square,
                // not in a blizzard ([`hail_mary_offered`]).
                if a == PlayerAction::HailMaryPass && !hail_mary_offered(pos, slot) {
                    continue;
                }
                // Re-declaring a declared MOVE changes nothing (but a declared jump, which it
                // takes back).
                if a == PlayerAction::Move
                    && pos.acting.slot == slot
                    && pos.acting.action == Some(PlayerAction::Move)
                    && !pos.acting.flag(crate::state::ap::JUMPING)
                {
                    continue;
                }
                if let Some(team_mates) = composite_side(pos, slot, a) {
                    // `composite_target` holds a target on the pitch, not `slot`, on the side
                    // asked (any side for ALL_YOU_CAN_EAT): only those bits are read.
                    let side = if a == PlayerAction::AllYouCanEat {
                        others
                    } else if team_mates {
                        mates
                    } else {
                        others & !mates
                    };
                    // [`composite_target`] by the masks read above.
                    let mut cand = side
                        & match a {
                            PlayerAction::Foul => !standing_on,
                            PlayerAction::Stab
                            | PlayerAction::BreatheFire
                            | PlayerAction::Chainsaw
                            | PlayerAction::Chomp
                            | PlayerAction::ProjectileVomit
                            | PlayerAction::TheFlashingBlade => standing_on & near1,
                            PlayerAction::KickEmBlock => near1,
                            PlayerAction::ViciousVines => near2,
                            _ => !0,
                        };
                    #[cfg(debug_assertions)]
                    {
                        let mut all = side;
                        while all != 0 {
                            let t = all.trailing_zeros() as u8;
                            all &= all - 1;
                            debug_assert_eq!(cand >> t & 1 == 1, composite_target(pos, slot, a, t, team_mates), "composite mask {:?} {} {}", a, slot, t);
                        }
                    }
                    while cand != 0 {
                        let t = cand.trailing_zeros() as u8;
                        cand &= cand - 1;
                        {
                            // The Flashing Blade (12-26 merge, once a game), Kick 'Em Block and
                            // Vicious Vines (round 5): tried.
                            // (m37 r7) A Hail Mary thrower with a skill that adds strength to the
                            // pass: StepHailMaryPass refuses him (its dialog is not ported), so
                            // tried.
                            if matches!(a, PlayerAction::TheFlashingBlade | PlayerAction::KickEmBlock | PlayerAction::ViciousVines)
                                || a == PlayerAction::HailMaryPass && pos.players[slot as usize].has_prop(prop::CAN_ADD_STRENGTH_TO_PASS)
                            {
                                self.try_kind(act::ACTIVATE_WITH_TARGET, slot as i16, a as i16 | (t as i16) << 8);
                            } else {
                                self.put_slot(act::ACTIVATE_WITH_TARGET, slot, t as u32, a as u32, slot as i16, a as i16 | (t as i16) << 8);
                            }
                        }
                    }
                }
                // ALL_YOU_CAN_EAT bare: tried (its composite form is the agents' command).
                if a == PlayerAction::AllYouCanEat {
                    if pos.players[slot as usize].has_skill(SkillId::AllYouCanEat) {
                        self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                    }
                    continue;
                }
                // The declarations of a skill (the client offers them to its players only; the
                // step itself does not look): tried, for the players with the skill.
                if let Some(s) = skill_action_skill(a) {
                    if has_action_skill(&pos.players[slot as usize], a, s) {
                        self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                    }
                    continue;
                }
                // With nobody declared before, a declaration that ends at once leaves the
                // position as it was unless something on the way changes it: the pass state
                // every declaration resets (a bombardier left from before), the stalling mark,
                // a stand-up, a block target to wait for.
                let taken = match a {
                    // Without its target a foul is not ported.
                    PlayerAction::Foul => false,
                    // A bare keg by a Wisdom holder with nobody declared: the step does not
                    // deselect him, so the enhancement stays (star slice, 10 refused).
                    PlayerAction::ThrowKeg if declared && pos.acting.slot == NO_SLOT && !stale_scatter => pass_state || pos.g.stalling,
                    _ if declared => true,
                    // (m37 r22, class d) A thrower with the skill, nobody declared, no pass
                    // state, no stalling mark: refused, left out without the trial. The
                    // declaration (`declare_targetless`) resets the pass state (none here), makes
                    // him the acting player with the throw, clears STANDING_UP (so the moving
                    // updates touch nothing: the throw is not a moving action) and may set the
                    // stalling mark; `execute_step` has no target, so it clears the mark and ends
                    // the action, and EndSelecting's deselect leaves the position as it was (the
                    // same arm as the PASS below, which lists `pass_state || stalling`).
                    // (F13 tried it, for a position change met once in 67,683 decisions then;
                    // the oracle and the debug assertion below check the verdict.)
                    // (12-29) Tried again: the wide debug self-play (chaos_pact, gnome, goblin,
                    // halfling, ogre mirrors; 338 games) met such a declaration accepted (the
                    // put_alike assertion), so the verdict is not always "refused"; until the
                    // changing branch is named, each is tried (one trial a thrower).
                    // (12-30) The accepted ones were throwers not standing (star self-play: an
                    // active thrower left PICKED_UP, 66 of 66): `declare_targetless` clears
                    // STANDING_UP for a team-mate throw (init_selecting.rs :1092-1094), which a
                    // standing thrower does not have, so his declaration ends as it began. A
                    // standing thrower's is read as refused without the trial (debug builds and the
                    // oracle try it: `put_alike`); the others are tried.
                    PlayerAction::ThrowTeamMate | PlayerAction::KickTeamMate if !(pass_state || pos.g.stalling) => {
                        if standing {
                            self.put_alike(Action::new(act::ACTIVATE, slot as i16, a as i16), Trial::Refused);
                        } else {
                            self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                        }
                        false
                    }
                    // A bomb by a player without Bombardier (the agents never declare one; the
                    // self-play does, necromantic v nurgle seed 1): tried.
                    // It names him the bombardier and waits for the throw (taken) unless he is
                    // the bombardier already (tried).
                    // (m39 f17_cov_rare) So is a Bombardier's who is the bombardier already, with
                    // nobody acting (Bomber Dribblesnot, 15 of 309,781 selections: refused by
                    // both engines, listed as taken before).
                    PlayerAction::ThrowBomb if pos.g.original_bombardier == slot => {
                        self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                        false
                    }
                    PlayerAction::ThrowBomb if !pos.players[slot as usize].has_skill(SkillId::Bombardier) => true,
                    // Given up at once without a target (the deselect clears the stalling
                    // mark the declaration may have set).
                    PlayerAction::HandOver
                    | PlayerAction::Pass
                    | PlayerAction::ThrowTeamMate
                    | PlayerAction::KickTeamMate
                    | PlayerAction::HailMaryPass
                    | PlayerAction::Gaze
                    | PlayerAction::ThrowKeg => pass_state || pos.g.stalling,
                    // The punt sequence: a punter, or a stand-up; else it ends at once.
                    PlayerAction::Punt => {
                        !standing || pass_state || staller || crate::reroll::has_unused_skill_with(pos, slot, prop::CAN_PUNT)
                    }
                    // The block sequence without a defender: it waits when there is a player
                    // to block, else ends; a prone player stands up first.
                    PlayerAction::Stab
                    | PlayerAction::BreatheFire
                    | PlayerAction::Chainsaw
                    | PlayerAction::Chomp
                    | PlayerAction::ProjectileVomit => !standing || pass_state || staller || target_near(),
                    _ => true,
                };
                if taken {
                    self.put_slot(act::ACTIVATE, slot, 0, a as u32, slot as i16, a as i16);
                }
            }
            if move_only {
                continue;
            }
            if crate::limits::allows(pos, slot, Some(PlayerAction::Block)) {
                // The block without a defender: no stand-up (STANDING_UP is cleared).
                if declared || pass_state || staller || target_near() {
                    self.put_slot(act::ACTIVATE_BLOCK, slot, 0, NONE9, slot as i16, crate::steps::NO_PLAYER);
                }
                // The block with its defender: a standing opponent next to him (`block_target`
                // by the masks read above, m37 r13: the opponents of a player of the active team
                // are the idle team's).
                let mut opp = near1 & blockable_idle;
                #[cfg(debug_assertions)]
                {
                    let mut all = others & !mates;
                    while all != 0 {
                        let t = all.trailing_zeros() as u8;
                        all &= all - 1;
                        debug_assert_eq!(opp >> t & 1 == 1, block_target(pos, slot, t), "block target mask {} {}", slot, t);
                    }
                }
                while opp != 0 {
                    let t = opp.trailing_zeros() as u8;
                    opp &= opp - 1;
                    self.put_slot(act::ACTIVATE_BLOCK, slot, 0, t as u32, slot as i16, t as i16);
                }
            }
            let p = &pos.players[slot as usize];
            // (Not again for the declared mover who holds the enhancement already or whose skill
            // is used: the MOVE declaration and `avoid_dodging` change nothing then; star
            // slice, 11 refused.)
            let incorporeal_again = pos.acting.slot == slot
                && pos.acting.action == Some(PlayerAction::Move)
                && !pos.acting.flag(crate::state::ap::JUMPING)
                && (pos.players.grant() == Some(crate::players::Grant { slot, skill: SkillId::Incorporeal })
                    || !crate::reroll::has_unused_skill_with(pos, slot, prop::CAN_AVOID_DODGING));
            if p.has_skill(SkillId::Incorporeal) && !incorporeal_again && crate::limits::allows(pos, slot, Some(PlayerAction::Move)) {
                self.put_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_INCORPOREAL);
            }
            if p.has_skill(SkillId::ShotToNothing) && crate::limits::allows(pos, slot, Some(PlayerAction::PassMove)) && !p.has_prop(prop::PREVENT_REGULAR_PASS_ACTION) {
                self.put_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_SHOT_TO_NOTHING);
            }
        }
    }

    /// StepInitSelecting with a declared player, no target selection and not the second pass
    /// of a blitz, without trials: the path (from the move squares the declaration wrote), the
    /// jump of a declared MOVE, the deselect, the end of the turn, Fumblerooskie and the
    /// jump-without-modifiers skills, and the declarations of every player.
    fn declared_direct(&mut self) {
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        let p = &pos.players[slot as usize];
        let rage = p.has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION);
        // The dialog rule (12-27): a declared multiple blocker waits in the client's
        // SYNCHRONOUS_MULTI_BLOCK state (`SynchronousMultiBlockLogicModule`), which sends the
        // block targets, the deselect, the end of the turn and the acting player's own skill
        // declarations; no move (its MOVE answer sends nothing) and no other player.
        if pos.acting.action == Some(PlayerAction::MultipleBlock) {
            self.multi_block_wait(rage);
            return;
        }
        self.moves(act::MOVE, true);
        self.moves(act::BLITZ_MOVE, true);
        self.parked_passes();
        let selectable = pos.is_active_team(slot)
            && pos.board.state(slot).is_some_and(|s| s.is_active())
            && !crate::init_selecting::interrupted_by_dump_off(pos, slot);
        if pos.acting.action == Some(PlayerAction::Move)
            && selectable
            && crate::limits::allows(pos, slot, Some(PlayerAction::Move))
            && !pos.acting.flag(crate::state::ap::JUMPING)
        {
            self.put_kind(act::DECLARE_JUMP, 0, 0);
        }
        if !rage && !bomb_turn(pos) {
            if deselect_ported(pos) {
                self.put_kind(act::END_PLAYER_ACTION, 0, 0);
            }
            self.put_kind(act::END_TURN, 0, 0);
        }
        self.skill_uses_direct();
        self.multi_blocks();
        self.activations_direct();
    }

    /// StepInitSelecting with a declared thrower who has not thrown (the client's PASS state,
    /// `PassLogicModule`; the step's CLIENT_PASS arm): a PASS or HAIL_MARY_PASS player who holds
    /// the ball (a Hail Mary passer also without it) sends a pass to any square he clicks; a
    /// PASS_MOVE player who holds the ball and has not passed, to a team-mate with tackle zones
    /// he clicks (`canPlayerGetPass`; the animosity condition is not read: wider there). The
    /// step takes the pass when the turn's limits allow the throw (else it waits on: not
    /// listed). Put in the direct arm, tried in the oracle. (12-27: the parked Treacherous
    /// thrower of the forced set.)
    fn parked_passes(&mut self) {
        use crate::state::ap;
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        if slot == NO_SLOT || slot as usize >= SLOTS {
            return;
        }
        let action = pos.acting.action;
        // A bomb (the client's BOMB state, `BombLogicModule.fieldInteraction`): a Hail Mary bomb
        // to any square, a bomb to a square in range. Tried (rare; the bomb flow has its own
        // waits).
        if matches!(action, Some(PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb)) {
            if !crate::limits::allows(pos, slot, action) {
                return;
            }
            let from = pos.board.coord(slot);
            for i in 0..SQUARES {
                let c = Coord::from_index(i);
                if action == Some(PlayerAction::HailMaryBomb) || crate::passing::pass_distance(pos, from, c).is_some() {
                    self.try_kind(act::PASS, c.pack(), 0);
                }
            }
            return;
        }
        let hmp = action == Some(PlayerAction::HailMaryPass);
        let ball = crate::select::has_ball(pos, slot);
        let pass_action = if hmp { PlayerAction::HailMaryPass } else { PlayerAction::Pass };
        let any_square = hmp || (ball && action == Some(PlayerAction::Pass));
        let to_mates = !any_square && ball && action == Some(PlayerAction::PassMove) && !pos.acting.flag(ap::HAS_PASSED);
        if !(any_square || to_mates) || !crate::limits::allows(pos, slot, Some(pass_action)) {
            return;
        }
        if any_square {
            for i in 0..SQUARES {
                let c = Coord::from_index(i).pack();
                if self.direct {
                    self.put_kind(act::PASS, c, 0);
                } else {
                    self.try_kind(act::PASS, c, 0);
                }
            }
        } else {
            for t in 0..SLOTS as u8 {
                if t != slot && is_home_slot(t) == is_home_slot(slot) && on_pitch(pos, t) && pos.board.state(t).is_some_and(|s| s.has_tacklezones()) {
                    let c = pos.board.coord(t).pack();
                    if self.direct {
                        self.put_kind(act::PASS, c, 0);
                    } else {
                        self.try_kind(act::PASS, c, 0);
                    }
                }
            }
        }
    }

    /// StepInitSelecting with a declared multiple blocker (the client's SYNCHRONOUS_MULTI_BLOCK
    /// state): the target pairs, the deselect, the end of the turn (unless a rage roll comes
    /// first) and his own skill declarations the state offers. The ends are put in the direct
    /// arm and tried in the oracle (the same codes).
    fn multi_block_wait(&mut self, rage: bool) {
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        let p = &pos.players[slot as usize];
        if !rage {
            if self.direct {
                if deselect_ported(pos) {
                    self.put_kind(act::END_PLAYER_ACTION, 0, 0);
                }
                self.put_kind(act::END_TURN, 0, 0);
            } else {
                self.try_kind(act::END_PLAYER_ACTION, 0, 0);
                self.try_kind(act::END_TURN, 0, 0);
            }
        }
        self.multi_blocks();
        for a in [
            PlayerAction::Treacherous,
            PlayerAction::WisdomOfTheWhiteDwarf,
            PlayerAction::RaidingParty,
            PlayerAction::LookIntoMyEyes,
            PlayerAction::BalefulHex,
            PlayerAction::BlackInk,
            PlayerAction::AutoGazeZoat,
        ] {
            if let Some(s) = skill_action_skill(a) {
                if has_action_skill(p, a, s) && crate::limits::allows(pos, slot, Some(a)) {
                    self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                }
            }
        }
    }

    /// The targets of a declared multiple block (`act::MULTI_BLOCK`, StepInitSelecting): one or
    /// two opponents next to him that can be blocked, in either order, the first also as a
    /// STAB when he has the skill (the pair's form, `steps::multi_block`); tried. Only while
    /// his action is MULTIPLE_BLOCK (the client sends the targets after that declaration).
    fn multi_blocks(&mut self) {
        use crate::steps::multi_block::{pair_of, STAB};
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        if slot == NO_SLOT || pos.acting.action != Some(PlayerAction::MultipleBlock) {
            return;
        }
        let stab = pos.players[slot as usize].has_skill(SkillId::Stab);
        for t1 in 0..SLOTS as u8 {
            if !block_target(pos, slot, t1) {
                continue;
            }
            for kind in [0, STAB] {
                if kind == STAB && !stab {
                    continue;
                }
                self.try_kind(act::MULTI_BLOCK, pair_of(t1, NO_SLOT) | kind, 0);
                for t2 in 0..SLOTS as u8 {
                    if t2 != t1 && block_target(pos, slot, t2) {
                        self.try_kind(act::MULTI_BLOCK, pair_of(t1, t2) | kind, 0);
                    }
                }
            }
        }
    }

    /// The skill uses StepInitSelecting and StepInitMoving take without trials: Fumblerooskie
    /// when it drops the ball (a moving action, the ball held, not dropped yet) and the
    /// jump-without-modifiers skills (StepInitSelecting only) while the player jumps with them
    /// not yet; for the skills of the players the prompt is about.
    fn skill_uses_direct(&mut self) {
        let ctx = self.ctx;
        let pos = &ctx.pos;
        let slot = pos.acting.slot;
        let mut seen = SkillSet([0; 4]);
        // The client's Fumblerooskie (`isFumblerooskieAvailable`: a skill with `canDropBall`,
        // the bb2025 roster skill Fumblerooski among them) sends CLIENT_USE_FUMBLEROOSKIE, the
        // command `UseSkill { Fumblerooskie, true }` whatever the skill (12-27: the 32 misses of
        // the full matrix were players with Fumblerooski).
        if slot != NO_SLOT && (slot as usize) < SLOTS && offers_fumblerooskie(pos, slot) && fumblerooskie_drops(pos) {
            self.put_kind(act::USE_SKILL, 1, SkillId::Fumblerooskie as i16);
        }
        for who in self.about() {
            if who == NO_SLOT || who as usize >= SLOTS {
                continue;
            }
            for s in new_skills(&mut seen, pos.players[who as usize].skills()) {
                if crate::props::skill_props(s).has(prop::CAN_DROP_BALL) {
                    // (Listed above, once.)
                } else if self.step == StepId::InitSelecting
                    && crate::props::skill_props(s).has(prop::CAN_IGNORE_JUMP_MODIFIERS)
                    && slot != NO_SLOT
                    && !pos.acting.flag(crate::state::ap::JUMPS_WITHOUT_MODIFIERS)
                {
                    self.put_kind(act::USE_SKILL, 1, s as i16);
                }
            }
        }
    }

    /// The trial form of [`Lister::activations`].
    fn activations_trial(&mut self) {
        let pos = self.ctx.pos;
        let move_only = move_only_turn(&pos);
        for slot in 0..SLOTS as u8 {
            if !pos.is_active_team(slot) || !on_pitch(&pos, slot) || !pos.board.state(slot).is_some_and(|s| s.is_active()) {
                continue;
            }
            for &a in DECLARABLE {
                if !crate::limits::allows(&pos, slot, Some(a)) || (move_only && a != PlayerAction::Move) {
                    continue;
                }
                if skill_action_skill(a).is_some_and(|s| !has_action_skill(&pos.players[slot as usize], a, s)) {
                    continue;
                }
                if a == PlayerAction::HailMaryPass && !hail_mary_offered(&pos, slot) {
                    continue;
                }
                if client_prevented_decls(&pos, slot) & decl_bit(a) != 0 {
                    continue;
                }
                self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                // The composite form with its target player: one code per target.
                if let Some(team_mates) = composite_side(&pos, slot, a) {
                    for t in 0..SLOTS as u8 {
                        if composite_target(&pos, slot, a, t, team_mates) {
                            self.try_kind(act::ACTIVATE_WITH_TARGET, slot as i16, a as i16 | (t as i16) << 8);
                        }
                    }
                }
            }
            if move_only {
                continue;
            }
            if crate::limits::allows(&pos, slot, Some(PlayerAction::Block)) {
                self.try_kind(act::ACTIVATE_BLOCK, slot as i16, crate::steps::NO_PLAYER);
                for t in 0..SLOTS as u8 {
                    if block_target(&pos, slot, t) {
                        self.try_kind(act::ACTIVATE_BLOCK, slot as i16, t as i16);
                    }
                }
            }
            if pos.players[slot as usize].has_skill(SkillId::Incorporeal) {
                self.try_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_INCORPOREAL);
            }
            if pos.players[slot as usize].has_skill(SkillId::ShotToNothing) && !pos.players[slot as usize].has_prop(prop::PREVENT_REGULAR_PASS_ACTION) {
                self.try_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_SHOT_TO_NOTHING);
            }
        }
    }
}

/// The dialog rule (12-27): in a kick-off return and a pass block the client's state
/// (`KickoffReturnLogicModule`, `PassBlockLogicModule`) offers a player the MOVE declaration
/// only (and END_MOVE); no blitz, block, pass or skill declaration. The engine takes the others
/// (engine self-play set c: a blitz declared in either turn, then END_TURN at
/// SelectBlitzTarget, stalled both engines, 5 of 8 class B).
#[inline]
fn move_only_turn(pos: &Position) -> bool {
    matches!(pos.g.turn_mode, crate::enums::TurnMode::KickoffReturn | crate::enums::TurnMode::PassBlock)
}

/// `HandOverLogicModule.canPlayerGetHandOver` for a HAND_OVER_MOVE player at StepInitMoving:
/// the ball in his hands, a team-mate next to him with tackle zones (the HAND_OVER form, which
/// may name an opponent, is played at StepInitSelecting's dispatch, not here). The step itself
/// takes any slot (full matrix: one Blood Lust vampire's hand-off ten squares away, an agent
/// command no client sends).
fn hand_off_target(pos: &Position, acting: Slot, slot: Slot) -> bool {
    slot != acting
        && on_pitch(pos, slot)
        && is_home_slot(slot) == is_home_slot(acting)
        && crate::select::has_ball(pos, acting)
        && pos.board.coord(slot).is_adjacent(pos.board.coord(acting))
        && pos.board.state(slot).is_some_and(|s| s.has_tacklezones())
}

/// Whether `a` is a command the engine takes and the Java client never sends at this decision,
/// for the cases where the list leaves such commands out on purpose (the probe counts them apart
/// from list gaps): a hand-off of a HAND_OVER_MOVE player to anybody but an adjacent team-mate
/// with tackle zones (`hand_off_target`), a declaration other than MOVE in a kick-off return
/// or pass block turn (`move_only_turn`), a block of a team-mate (12-30), an MVP nomination of
/// another size (12-29).
pub fn client_never_sends(pos: &Position, a: &Action) -> bool {
    let acting = pos.acting.slot;
    match a.kind {
        act::HAND_OFF => {
            acting != NO_SLOT
                && pos.acting.action == Some(PlayerAction::HandOverMove)
                && (a.a < 0 || a.a as usize >= SLOTS || !hand_off_target(pos, acting, a.a as Slot))
        }
        act::ACTIVATE | act::ACTIVATE_WITH_TARGET => {
            (a.a >= 0 && (a.a as usize) < SLOTS && client_prevented_decls(pos, a.a as Slot) & decl_bit_of(a.b & 0xff) != 0)
                || move_only_turn(pos) && (a.b & 0xff) != PlayerAction::Move as i16
                || (a.b & 0xff) == PlayerAction::HailMaryPass as i16
                    && (a.a < 0 || a.a as usize >= SLOTS || !hail_mary_offered(pos, a.a as Slot))
        }
        act::ACTIVATE_BLOCK => move_only_turn(pos),
        // (12-30) Shot to Nothing is a pass (SelectLogicModule :155-160, :182-190, offered under
        // `isPassActionAvailable` :311-315): not for a player who cannot pass.
        act::ACTIVATE_SKILL_MOVE => {
            a.b == act::SKILL_MOVE_SHOT_TO_NOTHING && a.a >= 0 && (a.a as usize) < SLOTS && pos.players[a.a as usize].has_prop(prop::PREVENT_REGULAR_PASS_ACTION)
        }
        // (12-30) A block of a team-mate of the acting player: the client blocks only a player it
        // can select as a block target, an opponent (`BlockLogicExtension.isBlockable` →
        // `isValidBlitzTarget`: `game.getTeamAway().hasPlayer(player)`, the client's own team
        // being home; :202-216). StepInitBlocking takes one.
        act::BLOCK => acting != NO_SLOT && a.a >= 0 && (a.a as usize) < SLOTS && a.a as Slot != acting && is_home_slot(a.a as Slot) == is_home_slot(acting),
        // (12-29) StepMvp's dialog (PlayerChoiceMode.MVP) asks for exactly
        // k = min(mvpNominations, eligible) players: another number of nominees (the step
        // takes any non-empty list) is never sent. The team is the first nominee's.
        act::MVP_NOMINATION => {
            let Some(first) = a.path.as_slice().first() else { return false };
            let t = (first.x as usize / TEAM_SLOTS).min(1);
            let k = (pos.g.mvp_nominations.max(0) as u32).min(mvp_eligible(pos, t).count_ones());
            a.path.len() as u32 != k
        }
        // (12-30) Fumblerooskie of a player whose own skill cancels canDropBall (My Ball): the
        // client does not offer it (`offers_fumblerooskie`); the step takes it.
        act::USE_SKILL => {
            a.b == SkillId::Fumblerooskie as i16 && acting != NO_SLOT && (acting as usize) < SLOTS && pos.players[acting as usize].has_prop(prop::CAN_DROP_BALL) && !offers_fumblerooskie(pos, acting)
        }
        _ => false,
    }
}

/// StepMvp's `find_eligible_player_ids` for team `t` (0 home, 1 away): not a star, mercenary
/// or infamous staff (`mvp_ineligible`), not dead or missing; a bit a team slot.
fn mvp_eligible(pos: &Position, t: usize) -> u32 {
    let mut eligible = 0u32;
    for i in 0..(pos.g.team_players[t] as usize).min(TEAM_SLOTS) {
        let dead = pos.board.state((t * TEAM_SLOTS + i) as Slot).is_some_and(|s| matches!(s.base(), crate::pstate::RIP | crate::pstate::MISSING));
        if pos.g.mvp_ineligible[t] & (1 << i) == 0 && !dead {
            eligible |= 1 << i;
        }
    }
    eligible
}

/// The dialog rule (m37 r7): the client offers HAIL_MARY_PASS to a player who can pass to any
/// square (`canPassToAnySquare`) when the weather is not a blizzard
/// (`LogicModule.isHailMaryPassActionAvailable`). The engine takes the declaration from anyone.
#[inline]
fn hail_mary_offered(pos: &Position, slot: Slot) -> bool {
    pos.players[slot as usize].has_prop(prop::CAN_PASS_TO_ANY_SQUARE) && pos.g.weather != crate::enums::Weather::Blizzard
}

/// (m37 r22) [`ttm_band`]'s answer out of the team-mate throw's range.
const TTM_OUT: u8 = 2;
const FIELD_WIDTH_U: usize = crate::geom::FIELD_WIDTH as usize;
const FIELD_HEIGHT_U: usize = crate::geom::FIELD_HEIGHT as usize;

/// (m37 r22) The team-mate throw's band (0 Quick, 1 Short, [`TTM_OUT`]) by the y distance (row)
/// and the x distance (column): the quick and short squares of `passing.rs`'s range table,
/// all within six squares.
const TTM_BANDS: [[u8; 7]; 7] = [
    [2, 0, 0, 0, 1, 1, 1],
    [0, 0, 0, 0, 1, 1, 1],
    [0, 0, 0, 1, 1, 1, 1],
    [0, 0, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 2],
    [1, 1, 1, 1, 1, 2, 2],
    [1, 1, 1, 1, 2, 2, 2],
];

/// (m37 r22) `passing::ttm_distance(from, to)` by [`TTM_BANDS`] ([`TTM_OUT`] for `None`).
#[inline]
fn ttm_band(from: Coord, to: Coord) -> u8 {
    if from.is_none() || to.is_none() {
        return TTM_OUT;
    }
    let dx = (to.x as i32 - from.x as i32).unsigned_abs() as usize;
    let dy = (to.y as i32 - from.y as i32).unsigned_abs() as usize;
    if dx < 7 && dy < 7 {
        TTM_BANDS[dy][dx]
    } else {
        TTM_OUT
    }
}

/// The dialog rule (12-27): in a bomb turn (a caught bomb that must be thrown on) the client's
/// BOMB state (`BombLogicModule`) has no END_MOVE (`TurnMode.allowEndPlayerAction` and
/// `isEndTurnActionAvailable`: not in a bomb turn) and its `endTurn` sends nothing, so the bomb
/// catcher is offered neither the deselect nor the end of the turn, at StepInitSelecting nor at
/// StepInitPassing. The engine takes both, as Java does, and keeps the BOMB_* turn mode for the
/// rest of the turn (COVERAGE_STATUS, suspected engine defects).
#[inline]
fn bomb_turn(pos: &Position) -> bool {
    use crate::enums::TurnMode as T;
    matches!(pos.g.turn_mode, T::BombHome | T::BombAway | T::BombHomeBlitz | T::BombAwayBlitz)
}

/// (m37 r7) StepInitPassing waiting for the dump-off's pass (DumpOff turn mode, the block's
/// defender throwing): the defending coach answers with CLIENT_PASS only (the engine's mixed
/// StepInitPassing surfaces the DumpOffTarget prompt; an END_TURN there would end the blocker's
/// turn and leave his block without an acting player, f1_matchups18 black_orc v dark_elf seed
/// 61549 decision 64), so neither end is listed.
#[inline]
fn dump_off_wait(pos: &Position) -> bool {
    pos.g.turn_mode == crate::enums::TurnMode::DumpOff && pos.g.defender_action == Some(PlayerAction::DumpOff)
}

/// The declarations [`legal`] tries for a player (ACTIVATE): those the agents' commands name.
const DECLARABLE: &[PlayerAction] = &[
    PlayerAction::Move,
    PlayerAction::Blitz,
    PlayerAction::Pass,
    PlayerAction::HailMaryPass,
    PlayerAction::HandOver,
    PlayerAction::PassMove,
    PlayerAction::HandOverMove,
    PlayerAction::Foul,
    PlayerAction::ThrowTeamMate,
    PlayerAction::KickTeamMate,
    PlayerAction::ThrowBomb,
    PlayerAction::AllYouCanEat,
    PlayerAction::Gaze,
    PlayerAction::Punt,
    PlayerAction::SecureTheBall,
    PlayerAction::ThrowKeg,
    PlayerAction::WisdomOfTheWhiteDwarf,
    PlayerAction::RaidingParty,
    PlayerAction::AutoGazeZoat,
    PlayerAction::BalefulHex,
    PlayerAction::ThenIStartedBlastin,
    PlayerAction::Treacherous,
    PlayerAction::Stab,
    PlayerAction::BreatheFire,
    PlayerAction::Chainsaw,
    PlayerAction::Chomp,
    PlayerAction::ProjectileVomit,
    PlayerAction::TheFlashingBlade,
    PlayerAction::BlackInk,
    // The 12-26 merge's declarations (round 5): skill declarations, tried.
    PlayerAction::FuriousOutburst,
    PlayerAction::KickEmBlock,
    PlayerAction::ViciousVines,
    PlayerAction::MultipleBlock,
    // Look Into My Eyes (12-27, reach lane's port): its skill declaration, tried.
    PlayerAction::LookIntoMyEyes,
    // (m37 r10) Catch of the Day: its skill declaration, tried. InitSelecting dispatches it
    // since 12-26, but the list left it out (the star oracle's 27 agent misses).
    PlayerAction::CatchOfTheDay,
];

/// (m37 r20) Bit `i`: `DECLARABLE[i]` lists nothing for a player without its skill in
/// [`Lister::activations_direct`]: the skill declarations ([`skill_action_skill`]; their
/// composite forms, The Flashing Blade, Kick 'Em Block and Vicious Vines, need the same skill in
/// [`composite_side`]) and ALL_YOU_CAN_EAT (composite and bare, both with the skill).
const SKILL_ONLY_DECL: u64 = {
    let mut m = 0u64;
    let mut i = 0;
    while i < DECLARABLE.len() {
        let a = DECLARABLE[i];
        if skill_action_skill(a).is_some() || matches!(a, PlayerAction::AllYouCanEat) {
            m |= 1 << i;
        }
        i += 1;
    }
    m
};

/// Bit of `a` in [`DECLARABLE`] (0 when it is not there).
const fn decl_bit(a: PlayerAction) -> u64 {
    let mut i = 0;
    while i < DECLARABLE.len() {
        if DECLARABLE[i] as u16 == a as u16 {
            return 1 << i;
        }
        i += 1;
    }
    0
}

/// [`decl_bit`] of a declaration's number (0 for none of [`DECLARABLE`]).
fn decl_bit_of(b: i16) -> u64 {
    DECLARABLE.iter().position(|&a| a as i16 == b).map_or(0, |i| 1 << i)
}

/// (12-30) The declarations the client's action menu never offers `slot` for a property of
/// his own skills (bb2025 SelectLogicModule :311-321, :362): `isPassActionAvailable` (Pass, and
/// Shot to Nothing under it) without `preventRegularPassAction` (LogicModule :382),
/// `isHandOverActionAvailable` without `preventRegularHandOverAction` (:404),
/// `isSecureTheBallActionAvailable` without `preventSecureTheBallAction` (:340). My Ball, No
/// Hands, No Ball and Ball & Chain carry the first two, Unsteady, No Ball and Ball & Chain the
/// third. The server's StepInitSelecting does not read them: the list is their only home.
fn client_prevented_decls(pos: &Position, slot: Slot) -> u64 {
    const PASSES: u64 = decl_bit(PlayerAction::Pass) | decl_bit(PlayerAction::PassMove) | decl_bit(PlayerAction::HailMaryPass);
    const HAND_OVERS: u64 = decl_bit(PlayerAction::HandOver) | decl_bit(PlayerAction::HandOverMove);
    let p = &pos.players[slot as usize];
    let mut m = 0;
    if p.has_prop(prop::PREVENT_REGULAR_PASS_ACTION) {
        m |= PASSES;
    }
    if p.has_prop(prop::PREVENT_REGULAR_HAND_OVER_ACTION) {
        m |= HAND_OVERS;
    }
    if p.has_prop(prop::PREVENT_SECURE_THE_BALL_ACTION) {
        m |= decl_bit(PlayerAction::SecureTheBall);
    }
    m
}

/// (m37 r20) The throws whose composite form needs the ball on the thrower's square.
const QUIET_BALL: u64 = decl_bit(PlayerAction::Pass) | decl_bit(PlayerAction::HailMaryPass) | decl_bit(PlayerAction::HandOver);

/// The skills of [`SKILL_ONLY_DECL`]'s declarations (with Blastin' Solves Everything, which
/// [`has_action_skill`] takes for THEN_I_STARTED_BLASTIN): a player who holds none of them
/// lists none of those declarations.
const SKILL_ONLY_SKILLS: SkillSet = {
    let mut s = [0u64; 4];
    let mut i = 0;
    while i < DECLARABLE.len() {
        let a = DECLARABLE[i];
        let k = match skill_action_skill(a) {
            Some(k) => Some(k),
            None if matches!(a, PlayerAction::AllYouCanEat) => Some(SkillId::AllYouCanEat),
            None => None,
        };
        if let Some(k) = k {
            s[k as usize >> 6] |= 1 << (k as usize & 63);
        }
        i += 1;
    }
    let b = SkillId::BlastinSolvesEverything as usize;
    s[b >> 6] |= 1 << (b & 63);
    SkillSet(s)
};

/// Bit `i`: `DECLARABLE[i]` is allowed to `slot` by `limits::allows` (and is MOVE in a
/// move-only turn).
#[inline]
fn declarable_mask(pos: &Position, slot: Slot, move_only: bool) -> u64 {
    let mut m = 0u64;
    for (i, &a) in DECLARABLE.iter().enumerate() {
        if crate::limits::allows(pos, slot, Some(a)) && !(move_only && a != PlayerAction::Move) {
            m |= 1 << i;
        }
    }
    m
}
const _: () = assert!(DECLARABLE.len() <= 64);

/// The declarations that have a composite form with a target player: `Some(true)` when the
/// target is a team-mate, `Some(false)` an opponent.
const fn target_side(a: PlayerAction) -> Option<bool> {
    match a {
        PlayerAction::Pass
        | PlayerAction::HailMaryPass
        | PlayerAction::HandOver
        | PlayerAction::PassMove
        | PlayerAction::HandOverMove
        | PlayerAction::ThrowTeamMate
        | PlayerAction::KickTeamMate => Some(true),
        PlayerAction::Foul
        | PlayerAction::Gaze
        | PlayerAction::ThrowBomb
        | PlayerAction::AllYouCanEat
        | PlayerAction::ThrowKeg
        | PlayerAction::Stab
        | PlayerAction::BreatheFire
        | PlayerAction::Chainsaw
        | PlayerAction::Chomp
        | PlayerAction::ProjectileVomit
        | PlayerAction::TheFlashingBlade
        | PlayerAction::KickEmBlock
        | PlayerAction::ViciousVines => Some(false),
        _ => None,
    }
}

/// Whether a declaration of `slot` is listed in its composite form with a target player
/// (`act::ACTIVATE_WITH_TARGET`), and on which side the target is (`Some(true)` team-mates):
/// a foul; the throws of the ball by its carrier; the team-mate throws, the gaze, the keg, the
/// bomb and the block alternatives by a player with their skill (`limits::allows` reads only
/// the once-a-turn limits; for another player the bare declaration is listed).
fn composite_side(pos: &Position, slot: Slot, a: PlayerAction) -> Option<bool> {
    let p = &pos.players[slot as usize];
    let ok = match a {
        PlayerAction::Pass | PlayerAction::HailMaryPass | PlayerAction::HandOver => pos.g.ball == pos.board.coord(slot),
        PlayerAction::ThrowTeamMate => p.has_skill(SkillId::ThrowTeamMate),
        PlayerAction::KickTeamMate => p.has_skill(SkillId::KickTeamMate),
        PlayerAction::Gaze => p.has_skill(SkillId::HypnoticGaze),
        // The keg once a game: with the skill used StepThrowKeg does nothing and the action
        // ends where it began (refused).
        PlayerAction::ThrowKeg => {
            p.has_skill(SkillId::BeerBarrelBash) && crate::reroll::has_unused_skill_with(pos, slot, crate::props::prop::CAN_THROW_KEG)
        }
        PlayerAction::ThrowBomb => p.has_skill(SkillId::Bombardier),
        PlayerAction::AllYouCanEat => p.has_skill(SkillId::AllYouCanEat),
        PlayerAction::Stab => p.has_skill(SkillId::Stab),
        PlayerAction::BreatheFire => p.has_skill(SkillId::BreatheFire),
        PlayerAction::Chainsaw => p.has_skill(SkillId::Chainsaw),
        PlayerAction::ProjectileVomit => p.has_skill(SkillId::ProjectileVomit),
        PlayerAction::TheFlashingBlade => p.has_skill(SkillId::TheFlashingBlade),
        PlayerAction::KickEmBlock => p.has_skill(SkillId::KickEmWhileTheyReDown),
        PlayerAction::ViciousVines => p.has_skill(SkillId::ViciousVines),
        PlayerAction::Foul | PlayerAction::Chomp => true,
        _ => false,
    };
    if ok {
        target_side(a)
    } else {
        None
    }
}

/// The targets of a composite declaration: on the pitch, on the side asked; a foul's is down,
/// a block alternative's a standing player next to `slot`.
fn composite_target(pos: &Position, slot: Slot, a: PlayerAction, t: Slot, team_mates: bool) -> bool {
    // (The two bombs of ALL_YOU_CAN_EAT name any player: the agents aim at team-mates too.)
    if t == slot || !on_pitch(pos, t) || a != PlayerAction::AllYouCanEat && (is_home_slot(t) == is_home_slot(slot)) != team_mates {
        return false;
    }
    let standing = pos.board.state(t).is_some_and(|s| s.is_standing());
    match a {
        PlayerAction::Foul => !standing,
        PlayerAction::Stab
        | PlayerAction::BreatheFire
        | PlayerAction::Chainsaw
        | PlayerAction::Chomp
        | PlayerAction::ProjectileVomit
        | PlayerAction::TheFlashingBlade => {
            standing && pos.board.coord(t).distance_in_steps(pos.board.coord(slot)) == 1
        }
        // Kick 'Em Block: an opponent next to him (the client's offer is a downed one; the
        // block is tried); Vicious Vines: an opponent up to two squares away (the client's is
        // two away; tried).
        PlayerAction::KickEmBlock => pos.board.coord(t).distance_in_steps(pos.board.coord(slot)) == 1,
        PlayerAction::ViciousVines => pos.board.coord(t).distance_in_steps(pos.board.coord(slot)) <= 2,
        _ => true,
    }
}

/// A defender `slot` can declare a block on: an opponent next to him that can be blocked.
fn block_target(pos: &Position, slot: Slot, t: Slot) -> bool {
    is_home_slot(t) != is_home_slot(slot)
        && on_pitch(pos, t)
        && pos.board.state(t).is_some_and(|s| s.can_be_blocked())
        && pos.board.coord(t).is_adjacent(pos.board.coord(slot))
}

/// A player `slot` can foul from where he stands (`act::FOUL` at StepInitMoving): an opponent
/// on the pitch next to him who is not standing.
fn foul_target(pos: &Position, slot: Slot, t: Slot) -> bool {
    is_home_slot(t) != is_home_slot(slot)
        && on_pitch(pos, t)
        && !pos.board.state(t).is_some_and(|s| s.is_standing())
        && pos.board.coord(t).is_adjacent(pos.board.coord(slot))
}

/// The skill a skill's own declaration needs (the client offers it to its players only).
const fn skill_action_skill(a: PlayerAction) -> Option<SkillId> {
    Some(match a {
        PlayerAction::RaidingParty => SkillId::RaidingParty,
        PlayerAction::AutoGazeZoat => SkillId::ExcuseMeAreYouAZoat,
        PlayerAction::BalefulHex => SkillId::BalefulHex,
        PlayerAction::ThenIStartedBlastin => SkillId::ThenIStartedBlastin,
        PlayerAction::BlackInk => SkillId::BlackInk,
        PlayerAction::TheFlashingBlade => SkillId::TheFlashingBlade,
        PlayerAction::WisdomOfTheWhiteDwarf => SkillId::WisdomOfTheWhiteDwarf,
        // (The fast step takes TREACHEROUS from anybody; the existing engine ignores it without
        // the skill: `legal_bridge`, seeds 30981 and 31171.)
        PlayerAction::Treacherous => SkillId::Treacherous,
        // Round 5 (12-26 merge): the star and skill declarations, for players with the skill.
        PlayerAction::FuriousOutburst => SkillId::FuriousOutburst,
        PlayerAction::KickEmBlock => SkillId::KickEmWhileTheyReDown,
        PlayerAction::ViciousVines => SkillId::ViciousVines,
        PlayerAction::MultipleBlock => SkillId::MultipleBlock,
        PlayerAction::LookIntoMyEyes => SkillId::LookIntoMyEyes,
        PlayerAction::CatchOfTheDay => SkillId::CatchOfTheDay,
        _ => return None,
    })
}

/// Whether a player has the skill a skill declaration needs: THEN_I_STARTED_BLASTIN also with
/// Blastin' Solves Everything (inducement probe: a star with that skill declares it, and the
/// game diff against the existing engine stays equal).
fn has_action_skill(p: &crate::state::PlayerData, a: PlayerAction, s: SkillId) -> bool {
    p.has_skill(s) || a == PlayerAction::ThenIStartedBlastin && p.has_skill(SkillId::BlastinSolvesEverything)
}

/// Bit per slot: [`on_pitch`].
#[inline]
fn on_pitch_mask(pos: &Position) -> u64 {
    let mut bits = pos.board.state_slots();
    let mut out = 0u64;
    while bits != 0 {
        let s = bits.trailing_zeros() as Slot;
        bits &= bits - 1;
        if pos.board.coord(s).is_on_pitch() {
            out |= 1 << s;
        }
    }
    out
}

/// The squares of the setting-up team's half (x 0..13 in the home frame, by x then y) with no
/// player on them (in the board's frame: the away team's squares transformed), as the square
/// field of a placement code, and how many there are.
fn free_half_squares(pos: &Position, home: bool) -> ([u32; 13 * 15], usize) {
    let mut out = [0u32; 13 * 15];
    let mut n = 0;
    for x in 0..13i8 {
        for y in 0..15i8 {
            let c = Coord::new(x, y);
            let mapped = if home { c } else { c.transform() };
            if pos.board.player_at(mapped) == NO_SLOT {
                out[n] = c.index() as u32;
                n += 1;
            }
        }
    }
    (out, n)
}

#[inline]
fn on_pitch(pos: &Position, slot: Slot) -> bool {
    pos.board.state(slot).is_some() && pos.board.coord(slot).is_on_pitch()
}

/// `n` over `k`.
const fn binomial(n: u64, k: u64) -> u64 {
    if k > n {
        return 0;
    }
    let mut r = 1u64;
    let mut i = 0;
    while i < k {
        r = r * (n - i) / (i + 1);
        i += 1;
    }
    r
}

/// StepInitSelecting's deselect (`deselect`) of the acting player runs on a ported branch
/// (no carried partner; an avoid-dodging enhancement only Incorporeal's tracked one).
fn deselect_ported(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    if p.has_prop(prop::CAN_CARRY_PARTNER) {
        return false;
    }
    let avoid_dodge = pos.players.grant() == Some(crate::players::Grant { slot, skill: SkillId::Incorporeal });
    !(!avoid_dodge
        && p.has_prop(prop::CAN_AVOID_DODGING)
        && crate::reroll::only_skill_with(pos, slot, prop::CAN_AVOID_DODGING) != Some(Some(SkillId::Incorporeal)))
}

/// The skills of a set in [`SkillId::ALL`] order (the second field: the word reached).
struct SkillBits(SkillSet, usize);

impl Iterator for SkillBits {
    type Item = SkillId;

    #[inline]
    fn next(&mut self) -> Option<SkillId> {
        while self.1 < 4 {
            let b = self.0 .0[self.1];
            if b == 0 {
                self.1 += 1;
                continue;
            }
            self.0 .0[self.1] = b & (b - 1);
            let i = self.1 * 64 + b.trailing_zeros() as usize;
            if i < SkillId::COUNT {
                return Some(SkillId::ALL[i]);
            }
        }
        None
    }
}

/// The skills of `skills` not in `seen`, which takes them in.
#[inline]
fn new_skills(seen: &mut SkillSet, skills: &SkillSet) -> SkillBits {
    let mut new = SkillSet([0; 4]);
    for w in 0..4 {
        new.0[w] = skills.0[w] & !seen.0[w];
        seen.0[w] |= new.0[w];
    }
    SkillBits(new, 0)
}

/// The players the blitz target dialog lets the client name (`SelectBlitzTargetLogicModule`):
/// the acting player (ends the move) and the opposing players on the pitch who can be blocked
/// (`BlockLogicExtension.isValidBlitzTarget`) and can be reached (`canBeBlitzed`: next to the
/// blitzer, or a free square next to the target within reach, [`blitz_reach`]).
fn blitz_targets(pos: &Position) -> u64 {
    let slot = pos.acting.slot;
    if slot == NO_SLOT || slot as usize >= SLOTS {
        return 0;
    }
    let mut mask = 1u64 << slot;
    let from = pos.board.coord(slot);
    let mut reach: Option<crate::board::Columns> = None;
    for t in 0..SLOTS as u8 {
        if is_home_slot(t) != is_home_slot(slot) && on_pitch(pos, t) && pos.board.state(t).is_some_and(|s| s.can_be_blocked()) {
            let at = pos.board.coord(t);
            let ok = from.is_adjacent(at) || {
                let r = reach.get_or_insert_with(|| blitz_reach(pos, slot, from));
                next_to_set(r, at)
            };
            if ok {
                mask |= 1 << t;
            }
        }
    }
    mask
}

/// `PathFinderWithMultiJump.getPathToBlitzTarget` without the jumps: the free pitch squares
/// the blitzer reaches over free squares (any square next to the last, tackle zones ignored as
/// in the client's theoretical range) in at most MA - moved + 1 steps (+2 with Sprint's
/// `canMakeAnExtraGfi`: the rushes less the square the block itself costs), his own square
/// included. A target reachable only by a jump is left out (narrower than the client there).
/// A flood fill over the column bit sets: about 26 words a step.
fn blitz_reach(pos: &Position, slot: Slot, from: Coord) -> crate::board::Columns {
    use crate::board::{COLS, ROWS_MASK};
    let p = &pos.players[slot as usize];
    let steps = pos.ma(slot) as i32 - pos.acting.current_move as i32 + if p.has_prop(prop::CAN_MAKE_AN_EXTRA_GFI) { 2 } else { 1 };
    let occ = pos.board.occupied_squares();
    let mut reach = [0u16; COLS];
    if !from.is_on_pitch() {
        return reach;
    }
    reach[from.x as usize] = 1 << from.y;
    for _ in 0..steps.max(0) {
        let mut next = reach;
        let mut grew = false;
        for x in 0..COLS {
            let mut g = reach[x];
            if x > 0 {
                g |= reach[x - 1];
            }
            if x + 1 < COLS {
                g |= reach[x + 1];
            }
            g |= g << 1 | g >> 1;
            let add = g & !occ[x] & ROWS_MASK & !reach[x];
            if add != 0 {
                next[x] |= add;
                grew = true;
            }
        }
        reach = next;
        if !grew {
            break;
        }
    }
    reach
}

/// Whether a square of `set` lies next to the pitch square `c`.
#[inline]
fn next_to_set(set: &crate::board::Columns, c: Coord) -> bool {
    let rows = (0x7u32 << c.y as u32 >> 1) as u16 & crate::board::ROWS_MASK;
    let x = c.x as usize;
    (x > 0 && set[x - 1] & rows != 0) || set[x] & rows & !(1 << c.y) != 0 || (x + 1 < set.len() && set[x + 1] & rows != 0)
}

/// The players StepMoveDodge's Arm Bar choice lists (`fail_dodge`): the opponents of the dodger
/// next to the square left, with tackle zones, able to move, with the Arm Bar property, not the
/// thrower; none once the choice is made. Bit `slot` of the mask.
fn arm_bar_players(pos: &Position, e: &crate::stack::Entry) -> u64 {
    use crate::steps::move_dodge::{ARM_BAR_CHOICE, ARM_BAR_MASK, FROM, ROLL};
    let slot = pos.acting.slot;
    if slot == NO_SLOT || e.p[ROLL] & (ARM_BAR_CHOICE | ARM_BAR_MASK) != 0 || e.p[FROM] == 0 {
        return 0;
    }
    let from = crate::steps::word_sq(e.p[FROM]);
    if from.is_none() {
        return 0;
    }
    let opp_home = !is_home_slot(slot);
    let mut mask = 0u64;
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT
            && is_home_slot(s) == opp_home
            && s != pos.g.thrower
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones() && st.is_able_to_move())
            && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE)
        {
            mask |= 1 << s;
        }
    }
    mask
}

/// `UseSkill { Fumblerooskie, true }` changes the position (`init_moving::fumblerooskie`): a
/// moving action, the ball held by the acting player, not dropped yet.
fn fumblerooskie_drops(pos: &Position) -> bool {
    let slot = pos.acting.slot;
    slot != NO_SLOT
        && pos.acting.action.is_some_and(crate::moves::is_moving)
        && crate::select::has_ball(pos, slot)
        && !(pos.g.ball_moving && pos.acting.flag(crate::state::ap::FUMBLEROOSKIE_PENDING))
}

/// (12-30) The client offers Fumblerooskie (`LogicModule.isFumblerooskieAvailable` :579-582)
/// on `UtilCards.hasUncanceledSkillWithProperty(player, canDropBall)` (UtilCards :47-53): a
/// skill with the property and none of the player's own skills cancelling it, which My Ball
/// does (`cancelsCanDropBall`). The only uncancelled-property test of the client's logic
/// modules besides the multiple block's (LogicModule :305-308, `multi_blocks`).
fn offers_fumblerooskie(pos: &Position, slot: Slot) -> bool {
    let p = &pos.players[slot as usize];
    p.has_prop(prop::CAN_DROP_BALL) && !p.has_prop(prop::CANCELS_CAN_DROP_BALL)
}

/// Every legal action at the decision `m` waits for, in `buf` (`buf.n` codes).
pub fn legal<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, buf: &mut LegalBuf, s: &mut Scratch) -> Status {
    buf.n = 0;
    buf.n_sets = 0;
    buf.truncated = false;
    buf.unported = 0;
    buf.trials = 0;
    let Some(e) = m.current() else { return Status::NoDecision };
    let step = e.step;
    let direct = !s.oracle;
    let mut l = Lister { m, ctx, buf, s, overflow: false, direct, searched: None, route_block: None, step };
    let acting = ctx.pos.acting.slot;
    let acting_at = if acting != NO_SLOT { ctx.pos.board.coord(acting) } else { Coord::NONE };
    match step {
        StepId::InitSelecting => {
            if acting == NO_SLOT {
                l.activations();
                if direct && ctx.pos.target.is_none() {
                    l.put_kind(act::END_TURN, 0, 0);
                } else {
                    l.try_kind(act::END_TURN, 0, 0);
                }
            } else if direct && ctx.pos.target.is_none() {
                l.declared_direct();
            } else if ctx.pos.target.is_none() && ctx.pos.acting.action == Some(PlayerAction::MultipleBlock) {
                // (The oracle: the same dialog, every code tried.)
                let rage = ctx.pos.players[acting as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION);
                l.multi_block_wait(rage);
            } else {
                // A declared player waits for his path, a block target or the end.
                l.moves(act::MOVE, true);
                l.moves(act::BLITZ_MOVE, true);
                if ctx.pos.target.is_none() {
                    l.parked_passes();
                }
                for slot in 0..SLOTS as u8 {
                    if on_pitch(&ctx.pos, slot) && is_home_slot(slot) != is_home_slot(acting) {
                        l.try_kind(act::BLOCK, slot as i16, 0);
                    }
                }
                l.players(act::SELECT_PLAYER);
                l.try_kind(act::SELECT_NONE, 0, 0);
                // (m37 r20) The second pass of a blitz takes BLOCK, MOVE, BLITZ_MOVE, the ends,
                // the selections and ACKNOWLEDGE (and USE_SKILL while the block-die question is
                // open); `init_selecting::command` turns every other command away unported, so
                // the jump, the skill uses, the multiple blocks and the declarations list
                // nothing there. (The oracle tries them all.)
                let second_pass = direct && crate::init_selecting::blitz_wait(&ctx.pos) && !crate::init_selecting::rage_player(&ctx.pos);
                if !second_pass {
                    l.try_kind(act::DECLARE_JUMP, 0, 0);
                }
                if !bomb_turn(&ctx.pos) {
                    l.ends();
                }
                // (12-30, accepted_codes) The end of a committed blitz that has neither moved
                // nor blocked: the client's deselect opens DialogConfirmEndAction (bb2025
                // StepInitSelecting :149-154; the fast core's step waits unchanged, the dialog
                // implied by the position, `confirm_open`) and its yes sends CLIENT_CONFIRM
                // (DialogConfirmEndActionHandler :34-35), which ends the action (:103-106). No
                // other code reaches that outcome, so the two commands are listed as the one
                // that changes the game, ACKNOWLEDGE; the bridge sends the engine both
                // (`legal_bridge::pre_command`).
                if crate::init_selecting::blitz_wait(&ctx.pos) && crate::init_selecting::confirm_open(&ctx.pos) {
                    l.try_kind(act::ACKNOWLEDGE, 0, 0);
                }
                if !second_pass || crate::init_selecting::blitz_block_skill(&ctx.pos) {
                    l.skill_uses();
                }
                if !second_pass {
                    l.multi_blocks();
                    l.activations();
                }
            }
        }
        StepId::InitMoving if direct && !ctx.pos.acting.flag(crate::state::ap::BLOOD_LUST_DISCARDS_MOVE_STACK) => {
            // StepInitMoving's commands without trials: the path, the end of the action and
            // of the turn, the jump, the throw of a MOVE form, Fumblerooskie.
            l.moves(act::MOVE, false);
            l.put_kind(act::END_PLAYER_ACTION, 0, 0);
            l.put_kind(act::END_TURN, 0, 0);
            if acting != NO_SLOT && ctx.pos.acting.action.is_some() && !ctx.pos.acting.flag(crate::state::ap::JUMPING) {
                l.put_kind(act::DECLARE_JUMP, 0, 0);
            }
            // The throw of a PASS_MOVE: any square (one out of range dispatches PASS with no
            // target, and StepInitPassing asks again).
            if acting != NO_SLOT && ctx.pos.acting.action == Some(PlayerAction::PassMove) {
                for i in 0..SQUARES {
                    l.put_kind(act::PASS, Coord::from_index(i).pack(), 0);
                }
            }
            if acting != NO_SLOT && ctx.pos.acting.action == Some(PlayerAction::HandOverMove) {
                for slot in 0..SLOTS as u8 {
                    if hand_off_target(&ctx.pos, acting, slot) {
                        l.put_kind(act::HAND_OFF, slot as i16, 0);
                    }
                }
            }
            // The foul of a FOUL_MOVE player who has not fouled: a downed opponent next to him
            // (the client's offer; the step dispatches any target).
            if acting != NO_SLOT && ctx.pos.acting.action == Some(PlayerAction::FoulMove) && !ctx.pos.acting.flag(crate::state::ap::HAS_FOULED) {
                for slot in 0..SLOTS as u8 {
                    if foul_target(&ctx.pos, acting, slot) {
                        l.put_kind(act::FOUL, slot as i16, 0);
                    }
                }
            }
            l.skill_uses_direct();
            l.blitz_at_init_moving();
        }
        StepId::InitMoving => {
            l.moves(act::MOVE, false);
            l.blitz_at_init_moving();
            l.ends();
            l.try_kind(act::DECLARE_JUMP, 0, 0);
            if matches!(ctx.pos.acting.action, Some(PlayerAction::PassMove | PlayerAction::HailMaryPass)) {
                l.squares(act::PASS);
            }
            if ctx.pos.acting.action == Some(PlayerAction::HandOverMove) && acting != NO_SLOT {
                for slot in 0..SLOTS as u8 {
                    if hand_off_target(&ctx.pos, acting, slot) {
                        l.try_kind(act::HAND_OFF, slot as i16, 0);
                    }
                }
            }
            if ctx.pos.acting.action == Some(PlayerAction::FoulMove) && acting != NO_SLOT {
                for slot in 0..SLOTS as u8 {
                    if foul_target(&ctx.pos, acting, slot) {
                        l.try_kind(act::FOUL, slot as i16, 0);
                    }
                }
            }
            l.skill_uses();
        }
        // StepBlockRoll waiting for the defender's die (`block_roll::PH_DEFENDER_DIE`): the
        // defender's dialog, the die only.
        StepId::BlockRoll if e.phase & crate::steps::block_roll::PH_DEFENDER_DIE != 0 => {
            for i in 0..3 {
                l.try_kind(act::BLOCK_CHOICE, i, 0);
            }
        }
        StepId::BlockRoll => {
            // With a negative dice count and the bit clear the wait is the attacker's re-roll
            // prompt (the team or the skill half, m33: the decline leads to the defender's die,
            // `block_roll::declined_half`): the re-roll answers only, the die is the defender's.
            let own_die = e.p[crate::steps::block_roll::NR_OF_DICE] >= 0;
            // (m37 r19) Commands the step reads alike, one trial a class (`put_alike`: the
            // oracle and debug builds try each). USE_PRO_BLOCK with no re-roll source held:
            // `block_roll::command` sets the source PRO and DIE_INDEX = i + 1, so the entry
            // changes whatever i is, and the run reads i only in `replace_die`, which writes a
            // die or nothing and leaves the verdict alone. (BLOCK_CHOICE past the dice rolled is
            // not alike: lineman 1-20 with the second and third index read as one listed a
            // refused third index in 9 games.)
            use crate::steps::block_roll::{source, src, STATE};
            let alike = direct && source(e.p[STATE]) == src::NONE;
            let mut pro = None;
            // (m37 r22, class d) The skill re-roll answers of a player without the skill, with no
            // named source: `block_roll::command` sets the re-rolled action BLOCK and the source
            // (Pro also the die index), `roll_pass` finds no re-roll in the skill (`use_skill`:
            // Brawler not held; `use_pro`: no `canRerollOncePerTurn` skill) and changes nothing
            // else, and the wait shows the die (`wait_half`: a source is held). Refused when the
            // entry was that already (the trial's compare), else accepted. Listed by that entry
            // (`put_alike`: debug builds and the oracle try each).
            let quiet_use = direct && acting != NO_SLOT && ctx.pos.g.named_re_roll == crate::reroll::named::NONE;
            let after_use = |source_v: i16, die: Option<i16>| {
                use crate::steps::block_roll::{set_half, set_source, Half, DIE_INDEX, RR_SHIFT};
                let mut probe = *e;
                crate::reroll::set_action(&mut probe.p[STATE], RR_SHIFT, crate::reroll::action::BLOCK);
                set_source(&mut probe.p[STATE], source_v);
                if let Some(i) = die {
                    probe.p[DIE_INDEX] = i + 1;
                }
                set_half(&mut probe, Half::Die);
                if probe == *e {
                    Trial::Refused
                } else {
                    Trial::Accepted
                }
            };
            let no_pro = quiet_use && !ctx.pos.players[acting as usize].has_prop(prop::CAN_REROLL_ONCE_PER_TURN);
            let no_brawler = quiet_use && !ctx.pos.players[acting as usize].has_skill(SkillId::Brawler);
            for i in 0..3 {
                if own_die {
                    // (m37 r20) BLOCK_CHOICE naming a die that was rolled: `block_roll::command`
                    // sets the block result from it, and the run (a waiting step holds no result:
                    // with one it goes Next at once) goes Next without a die, the step's entry
                    // gone; nothing after it is unported in an entered game (the site table:
                    // class a impossible, c refused at entry, b and d at a decision only), so the
                    // wait it reaches, or its first die, accepts it. Listed without a trial when
                    // the early stop is settled (debug builds and the oracle try each). An index
                    // past the dice rolled leaves the result unset: with no re-roll of the block
                    // held (the re-rolled action is not BLOCK) and a dice count, `roll_pass`
                    // falls through to a fresh roll of the dice, whose first die accepts it;
                    // else (a re-roll held: the run may come back to the same wait) tried.
                    use crate::steps::block_roll::{BLOCK_RESULT, BLOCK_ROLL, NR_OF_DICE, RR_SHIFT, STATE};
                    let rolled = crate::steps::packed_die(e.p[BLOCK_ROLL], i as usize) != 0;
                    let fresh = crate::reroll::action_of(e.p[STATE], RR_SHIFT) != crate::reroll::action::BLOCK && e.p[NR_OF_DICE] > 0;
                    debug_assert!(!direct || e.p[BLOCK_RESULT] == 0, "a waiting BlockRoll holds a result");
                    if direct && (rolled || fresh) && early_stop::EARLY_STOP_ALL {
                        l.put_alike(Action::new(act::BLOCK_CHOICE, i, 0), Trial::Accepted);
                    } else {
                        l.try_kind(act::BLOCK_CHOICE, i, 0);
                    }
                }
                if no_pro {
                    l.put_alike(Action::new(act::USE_PRO_BLOCK, i, 0), after_use(src::PRO, Some(i)));
                } else if alike {
                    l.try_alike(Action::new(act::USE_PRO_BLOCK, i, 0), &mut pro);
                } else {
                    l.try_kind(act::USE_PRO_BLOCK, i, 0);
                }
            }
            if no_brawler {
                l.put_alike(Action::new(act::USE_BRAWLER, 0, 0), after_use(src::BRAWLER, None));
            } else {
                l.try_kind(act::USE_BRAWLER, 0, 0);
            }
            // (12-30) CLIENT_USE_HATRED, which `block_roll::command` takes like USE_BRAWLER (the
            // source "Hatred"): never listed before, a gap the per-kind reach showed (no set
            // played kind 83; the dwarf roster holds Hatred). Listed (tried) when the dialog
            // offers it (`block_roll::hatred_offered`, undecided included); otherwise
            // client_never_sends: the client sends it only for the dialog's HATRED source
            // (`DialogBlockRollPropertiesHandler.dialogClosed`, :99-100). (Listing it for every
            // block, by the Brawler rule, let the self-play reach a Pushback with nothing
            // listed: amazon mirror 990195.)
            if crate::steps::block_roll::hatred_offered(&ctx.pos, e) != Some(false) {
                l.try_kind(act::USE_HATRED, 0, 0);
            }
            // An accept naming its source is unported at StepBlockRoll (`steps::command`): only
            // the bare accept is tried (the oracle tries each).
            if direct {
                l.rerolls_block_roll(e);
            } else {
                l.rerolls();
            }
            // `block_roll::command` leaves USE_SKILL unported: tried by the oracle only.
            if !direct {
                l.skill_uses();
            }
            // The single-die skill re-rolls of the acting player's skills (`block_roll::src`).
            if acting != NO_SLOT {
                let p = &ctx.pos.players[acting as usize];
                for (b, s) in [
                    (4, SkillId::LordOfChaos),
                    (5, SkillId::UnstoppableMomentum),
                    (6, SkillId::WoodlandFury),
                    (7, SkillId::WorkingInTandem),
                ] {
                    if p.has_skill(s) {
                        let dice = e.p[crate::steps::block_roll::NR_OF_DICE].abs().min(3);
                        for i in 0..dice {
                            l.try_kind(act::USE_SINGLE_BLOCK_DIE, i, b);
                        }
                    }
                }
                // Savage Blow (round 5, star slice): any non-empty set of the dice, the indexes
                // in increasing order (`block_roll::pack_indexes`).
                if p.has_skill(SkillId::SavageBlow) {
                    let dice = e.p[crate::steps::block_roll::NR_OF_DICE].abs().min(3);
                    for set in 1..(1i16 << dice) {
                        let (mut n, mut packed) = (0i16, 0i16);
                        for i in 0..dice {
                            if set & 1 << i != 0 {
                                packed |= i << (3 * n);
                                n += 1;
                            }
                        }
                        l.try_kind(act::USE_MULTI_BLOCK_DICE, n, packed);
                    }
                }
            }
        }
        // StepPushback (the dialog rule): with a Stand Firm, Side Step or Grab question open
        // (`pushback::hooks` asks) the wait is that skill's dialog, USE_SKILL only (a PUSH_TO
        // there skips the question and pushes to the square named); else the push squares.
        StepId::Pushback if {
            let mut probe = *e;
            use crate::steps::pushback::{hooks, Held, Outcome};
            // (m37 r14) With the step's continuation entries (a long chain, a third answer).
            let mut held = Held::of_stack(&m.stack);
            matches!(hooks(&ctx.pos, &mut probe, &mut held), Outcome::AskStandFirm | Outcome::AskSideStep | Outcome::AskGrab)
        } => {
            if direct {
                l.skill_uses_by(|_, _| true);
            } else {
                l.skill_uses();
            }
        }
        StepId::Pushback => {
            // The squares within three of the attacker ([`Lister::squares_near`]'s order), the
            // free ones by class ([`Lister::push_square`]).
            let waiting = crate::steps::pushback::waiting_player(&ctx.pos, e, &crate::steps::pushback::Held::of_stack(&m.stack));
            let from = waiting.map(|(_, at)| at);
            let mut class: [Option<Trial>; 2] = [None, None];
            if acting_at.is_on_pitch() {
                for dx in -3..=3i8 {
                    for dy in -3..=3i8 {
                        let t = acting_at.add(dx, dy);
                        if t.is_on_pitch() && t != acting_at {
                            l.push_square(t, from, &mut class);
                        }
                    }
                }
            }
            // A long chain: the player the coming push moves can stand three squares away,
            // so the squares next to him reach past the ring above (full matrix, 1 miss).
            if let Some((_, at)) = waiting {
                for dx in -1..=1i8 {
                    for dy in -1..=1i8 {
                        let t = at.add(dx, dy);
                        let far = !acting_at.is_on_pitch()
                            || (t.x as i16 - acting_at.x as i16).abs() > 3
                            || (t.y as i16 - acting_at.y as i16).abs() > 3;
                        if t.is_on_pitch() && t != at && far {
                            l.try_kind(act::PUSH_TO, t.pack(), 0);
                        }
                    }
                }
            }
            // `pushback::command` files USE_SKILL's answer against the open question, whatever
            // skill it names: the answers share one trial each.
            if direct {
                l.skill_uses_by(|_, _| true);
            } else {
                l.skill_uses();
            }
        }
        // StepFollowup (the dialog rule): while the defender's Fend or Taunt question is open
        // (`prompt::followup_question`, the decider's test) the wait is that skill's dialog,
        // USE_SKILL only (a FOLLOWUP there would be the defender's coach choosing the
        // attacker's follow-up); else the attacker's follow-up dialog, FOLLOWUP only (a USE_SKILL
        // there files an answer for a question nobody asked).
        StepId::Followup => {
            if !prompt::followup_question(&ctx.pos, e) {
                l.yes_no(act::FOLLOWUP);
            } else if direct {
                // `followup::command` reads the skill of USE_SKILL only for Fend and Taunt: the
                // answers naming another skill share one trial each.
                l.skill_uses_by(|s, _| !matches!(s, SkillId::Fend | SkillId::Taunt));
            } else {
                l.skill_uses();
            }
        }
        // StepJuggernaut reads USE_SKILL Juggernaut only (no goes on; yes goes on when the
        // step holds the old defender state and its label, else it is unported); any other
        // command re-runs `start`, which asks again.
        StepId::Juggernaut if direct => {
            use crate::steps::juggernaut::{GOTO_ON_SUCCESS, OLD_DEFENDER_STATE};
            l.put_kind(act::USE_SKILL, 0, SkillId::Juggernaut as i16);
            if e.p[OLD_DEFENDER_STATE] != 0 && e.p[GOTO_ON_SUCCESS] != 0 {
                l.put_kind(act::USE_SKILL, 1, SkillId::Juggernaut as i16);
            }
        }
        // StepKickoff takes any square (`kick::command`).
        StepId::Kickoff if direct => {
            for i in 0..SQUARES {
                l.put_kind(act::KICK_BALL, Coord::from_index(i).pack(), 0);
            }
        }
        StepId::Kickoff => l.squares(act::KICK_BALL),
        // StepTouchback (the dialog rule): the receiving coach clicks one of his players on the
        // pitch with tackle zones (`TouchbackLogicModule`), not an opponent or a fallen player.
        StepId::Touchback => {
            // (m37 r22, class d) Waiting for the square (a touchback, no coordinate yet): a player
            // on the pitch has a square, so `touchback::command` writes it and `execute` puts the
            // ball there and ends the step (`Flow::Next`): the path changes, accepted. Listed by
            // that verdict (`put_alike`: debug builds and the oracle try each).
            use crate::steps::kickoff::touchback::{PH_COORDINATE, TOUCHBACK};
            let sure = direct && e.p[TOUCHBACK] != 0 && e.phase & PH_COORDINATE == 0;
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot)
                    && is_home_slot(slot) != ctx.pos.g.home_playing
                    && ctx.pos.board.state(slot).is_some_and(|s| s.has_tacklezones())
                {
                    if sure {
                        l.put_alike(Action::new(act::TOUCHBACK, slot as i16, 0), Trial::Accepted);
                    } else {
                        l.try_kind(act::TOUCHBACK, slot as i16, 0);
                    }
                }
            }
        }
        StepId::CoinChoice => l.yes_no(act::COIN_CHOICE),
        StepId::ReceiveChoice => l.yes_no(act::RECEIVE_CHOICE),
        // StepInitFouling takes END_TURN, END_PLAYER_ACTION and (m37 r11) FOUL
        // (`init_fouling::command`; every other command is unported). Waiting without the player
        // to foul (a foul dispatched without one): the client's foul state offers a downed
        // opponent next to the fouler.
        StepId::InitFouling if direct => {
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot) {
                    l.skip(Action::new(act::BLOCK, slot as i16, 0));
                }
            }
            if acting != NO_SLOT && e.p[crate::steps::init_fouling::DEFENDER] == 0 && !ctx.pos.acting.flag(crate::state::ap::HAS_FOULED) {
                for slot in 0..SLOTS as u8 {
                    if foul_target(&ctx.pos, acting, slot) {
                        l.try_kind(act::FOUL, slot as i16, 0);
                    }
                }
            }
            l.ends();
        }
        // StepSelectBlitzTarget (`select_blitz_target::command`): SELECT_PLAYER and END_TURN are
        // tried; BLOCK, SELECT_NONE and END_PLAYER_ACTION are unported; USE_SKILL "no" runs
        // the step again whatever skill it names (one trial for all), "yes" keeps the skill.
        StepId::SelectBlitzTarget if direct => {
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot) {
                    l.skip(Action::new(act::BLOCK, slot as i16, 0));
                }
            }
            // The dialog rule: the client sends the target for the acting player himself (the
            // end of the move) or a valid blitz target (`SelectBlitzTargetLogicModule`), not for
            // a team-mate or a fallen opponent.
            let targets = blitz_targets(&ctx.pos);
            for slot in 0..SLOTS as u8 {
                if targets & 1 << slot != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
            l.skip(Action::new(act::SELECT_NONE, 0, 0));
            l.skip(Action::new(act::END_PLAYER_ACTION, 0, 0));
            l.try_kind(act::END_TURN, 0, 0);
            l.skill_uses_by(|_, answer| answer == 0);
        }
        StepId::SelectBlitzTarget => {
            l.players(act::BLOCK);
            let targets = blitz_targets(&ctx.pos);
            for slot in 0..SLOTS as u8 {
                if targets & 1 << slot != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
            l.skill_uses();
        }
        // StepInitBlocking (`init_blocking::command`): BLOCK names the defender (the acting
        // player himself is turned away), the ends set their flags; SELECT_PLAYER and USE_SKILL
        // run the step again as it is, whatever they name: one trial stands for them all.
        StepId::InitBlocking if direct => {
            let mut rerun = None;
            // (m37 r20) A BLOCK naming any player on the pitch but the acting one: the step
            // (waiting with no defender, so neither end flag is set and no Blood Lust move is
            // pending) names him the defender, marks him BLOCKED and goes on with the block
            // sequence, whose block roll draws a die; nothing on the way is unported in an
            // entered game (the site table: class a impossible, c refused at entry, b and d at
            // a decision only) and the position and stack it waits at, if it waits before a
            // die, are not the ones it left (the step's entry is gone, the defender is set).
            // Accepted without a trial when the early stop is settled at the first die (the
            // trials it replaced were all accepted at their first die); debug builds try each.
            // (12-30) A BLOCK naming a team-mate is client_never_sends: the client blocks only a
            // player it can select as a block target, an opponent (`BlockLogicExtension
            // .isBlockable` → `isValidBlitzTarget`: `game.getTeamAway().hasPlayer(player)`, the
            // client's own team being home; :202-216). The engine takes one (a block on a
            // team-mate, then a team-mate's dump-off: the eng self-play, black_orc v dark_elf
            // 61559), so the list drops it.
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot) {
                    if slot == acting {
                        l.skip(Action::new(act::BLOCK, slot as i16, 0));
                    } else if client_never_sends(&ctx.pos, &Action::new(act::BLOCK, slot as i16, 0)) {
                        // Taken by the step, never sent: left out without a trial.
                    } else if early_stop::EARLY_STOP_ALL {
                        l.put_alike(Action::new(act::BLOCK, slot as i16, 0), Trial::Accepted);
                    } else {
                        l.try_kind(act::BLOCK, slot as i16, 0);
                    }
                }
            }
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot) {
                    l.try_alike(Action::new(act::SELECT_PLAYER, slot as i16, 0), &mut rerun);
                }
            }
            // (SELECT_NONE is unported here: `steps::command` takes it at its own steps only.)
            l.skip(Action::new(act::SELECT_NONE, 0, 0));
            l.ends();
            let mut seen = SkillSet([0; 4]);
            for who in l.about() {
                if who == NO_SLOT || who as usize >= SLOTS {
                    continue;
                }
                for s in new_skills(&mut seen, ctx.pos.players[who as usize].skills()) {
                    l.try_alike(Action::new(act::USE_SKILL, 0, s as i16), &mut rerun);
                    l.try_alike(Action::new(act::USE_SKILL, 1, s as i16), &mut rerun);
                }
            }
        }
        StepId::InitBlocking | StepId::InitFouling => {
            // (12-30) A BLOCK naming a team-mate is client_never_sends (the direct arm above).
            for slot in 0..SLOTS as u8 {
                if !on_pitch(&ctx.pos, slot) {
                    continue;
                }
                if !(step == StepId::InitBlocking && client_never_sends(&ctx.pos, &Action::new(act::BLOCK, slot as i16, 0))) {
                    l.try_kind(act::BLOCK, slot as i16, 0);
                }
            }
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
            l.skill_uses();
        }
        // StepSwarming (`kickoff::swarming::command`): PLACE_PLAYER places any player and
        // waits; listed as the setup does, for the swarming team's reserves (the non-linemen
        // were laid prone) and its players it put on the pitch this phase (active), to every
        // free square of its half; and the confirm.
        StepId::Swarming => {
            let pos = &ctx.pos;
            let home = pos.g.home_playing;
            let (free, nfree) = free_half_squares(pos, home);
            for slot in 0..SLOTS as u8 {
                if is_home_slot(slot) != home {
                    continue;
                }
                let Some(st) = pos.board.state(slot) else { continue };
                let on = pos.board.coord(slot).is_on_pitch();
                if !(st.base() == crate::pstate::RESERVE && !on || on && st.is_active()) {
                    continue;
                }
                l.put_placements(slot, &free[..nfree]);
            }
            l.try_kind(act::CONFIRM_SETUP, 0, 0);
        }
        StepId::DwarfenWisdom => {
            // StepDwarfenWisdom's three waits (`kickoff::dwarfen_wisdom`), all the handled
            // team's (the step gives it the play): the use-inducement dialog (the type or the
            // decline); the DWARFEN_WISDOM player choice (any non-empty set of the eligible
            // players, no more than the allowed number); in DWARFEN_WISDOM mode the placements
            // of the chosen players on the free squares of the half, and the end of the setup.
            use crate::steps::kickoff::dwarfen_wisdom as dw;
            let pos = &ctx.pos;
            let home = pos.g.home_playing;
            if pos.g.turn_mode == crate::enums::TurnMode::DwarfenWisdom {
                let (free, nfree) = free_half_squares(pos, home);
                let chosen = dw::selected(e);
                let base = if home { 0 } else { TEAM_SLOTS };
                for i in 0..TEAM_SLOTS {
                    if chosen >> i & 1 != 0 && pos.board.state((base + i) as Slot).is_some() {
                        l.put_placements((base + i) as u8, &free[..nfree]);
                    }
                }
                l.try_kind(act::END_TURN, 0, 0);
                l.try_kind(act::CONFIRM_SETUP, 0, 0);
            } else if e.p[dw::STATE] & dw::S_CONFIRMED == 0 {
                use crate::steps::init_inducement::ty;
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
                l.try_kind(act::USE_INDUCEMENT, ty::NONE, 0);
                l.try_kind(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0);
            } else {
                // (At most three players: every set has a code, the slots past the 20th in the
                // high or sparse form, `players_code`.)
                let elig = dw::eligible(e);
                let k = (dw::allowed(e).max(0) as u32).min(elig.count_ones());
                for size in 1..=k {
                    match l.put_subsets(act::DWARFEN_WISDOM_CHOICE, !home as u32, 0, elig, Some(size)) {
                        Subsets::Listed => {}
                        Subsets::Full => {
                            l.overflow = true;
                            break;
                        }
                        Subsets::Unencodable => return Status::Unsupported(step),
                    }
                }
            }
        }
        StepId::InitPassing if direct => {
            // StepInitPassing: a square in range of the thrower (the dump-off's defender, else
            // the acting player; a Hail Mary reaches every square), the two ends.
            let pos = &ctx.pos;
            let defender = match pos.target {
                Some(t) => t.selected,
                None => pos.g.defender,
            };
            let (thrower, action) = if defender != NO_SLOT && pos.g.defender_action == Some(PlayerAction::DumpOff) {
                (defender, pos.g.defender_action)
            } else {
                (acting, pos.acting.action)
            };
            let hail_mary = matches!(action, Some(PlayerAction::HailMaryPass) | Some(PlayerAction::HailMaryBomb));
            let from = if thrower == NO_SLOT { Coord::NONE } else { pos.board.coord(thrower) };
            for i in 0..SQUARES {
                let t = Coord::from_index(i);
                if hail_mary || from.is_some() && crate::passing::pass_distance(pos, from, t).is_some() {
                    l.put_kind(act::PASS, t.pack(), 0);
                }
            }
            // The ends: with a thrower set they end the throw (an action the step plays); without
            // one they only set their flag in the payload and the step waits on (taken while
            // the flag is not set yet: the payload changes; a second time changes nothing).
            // In a bomb turn the client's BOMB state sends neither (`TurnMode.allowEndPlayerAction`
            // is false, `BombLogicModule` has no end turn): an END_PLAYER_ACTION of the bomb
            // catcher there takes the bomb sequence's end without StepEndBomb (Java
            // StepEndPassing), and the turn mode stays BOMB_* for the rest of the turn.
            use crate::steps::init_passing::{FLAGS, F_END_PLAYER_ACTION, F_END_TURN, TARGET};
            if bomb_turn(pos) || dump_off_wait(pos) {
            } else if e.p[TARGET] != 0 {
                l.ends();
            } else {
                let ready = pos.g.thrower != NO_SLOT && pos.g.thrower_action.is_some();
                let playable = matches!(
                    pos.g.thrower_action,
                    Some(
                        PlayerAction::Pass
                            | PlayerAction::HandOver
                            | PlayerAction::ThrowBomb
                            | PlayerAction::HailMaryBomb
                            | PlayerAction::DumpOff
                            | PlayerAction::HailMaryPass
                    )
                );
                for (kind, flag) in [(act::END_TURN, F_END_TURN), (act::END_PLAYER_ACTION, F_END_PLAYER_ACTION)] {
                    if if ready { playable } else { e.p[FLAGS] & flag == 0 } {
                        l.put_kind(kind, 0, 0);
                    }
                }
            }
        }
        StepId::InitPassing => {
            l.squares(act::PASS);
            if !bomb_turn(&ctx.pos) && !dump_off_wait(&ctx.pos) {
                l.ends();
            }
        }
        StepId::Apothecary => {
            // `apothecary::command` plays USE_APOTHECARY and KEYWORD_SELECTION for the injured
            // player of the step's result only (any other player is unported): only he is tried
            // (the oracle tries every slot).
            let injured = crate::steps::apothecary::result(e).map(|i| i.defender as i16);
            let only = |slot: i16| !direct || injured == Some(slot);
            for slot in 0..SLOTS as i16 {
                if !only(slot) {
                    continue;
                }
                for b in [0, 1, 1 | 1 << 1, 1 | 2 << 1, 1 | 3 << 1] {
                    l.try_kind(act::USE_APOTHECARY, slot, b);
                }
            }
            l.rerolls();
            // The Regeneration inducements (Mortuary Assistant, Plague Doctor) or their decline.
            if e.p[crate::steps::apothecary::STATE] & (crate::steps::apothecary::ST_STATUS | crate::steps::apothecary::ST_PASSED)
                == crate::steps::apothecary::status::WAIT_FOR_IGOR_USE
            {
                use crate::steps::init_inducement::ty;
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
                l.try_kind(act::USE_INDUCEMENT, ty::MORTUARY_ASSISTANT, 0);
                l.try_kind(act::USE_INDUCEMENT, ty::PLAGUE_DOCTOR, 0);
            }
            // The Bretonnian Pastries (`knockout_reserve_service`): offered for the injured
            // player of a team with a use left, on their own or with the knock-out's apothecary
            // dialog; the answer names the pastries and the player (slot + 1).
            if let Some(i) = crate::steps::apothecary::result(e) {
                let t = !is_home_slot(i.defender) as usize;
                if crate::steps::apothecary::waits_for_knockout_reserve(e, i)
                    && ctx.pos.turn[t].inducements & crate::state::ind::KNOCKOUT_RESERVE != 0
                {
                    let pastries = crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES;
                    l.try_kind(act::USE_INDUCEMENT, pastries, i.defender as i16 + 1);
                }
            }
            // The raise-dead prompt: a position of the raising team's candidates.
            for t in 0..2usize {
                for a in 0..ctx.pos.players.raise().n[t] as i16 {
                    l.try_kind(act::POSITION_SELECTION, a, (t == 0) as i16);
                }
            }
            // The Getting Even keyword of the injured player.
            use crate::steps::apothecary as ap_step;
            if e.p[ap_step::STATE] & ap_step::ST_STATUS == ap_step::status::WAIT_FOR_GETTING_EVEN {
                for slot in 0..SLOTS as i16 {
                    if !only(slot) {
                        continue;
                    }
                    if l.try_kind(act::KEYWORD_SELECTION, slot, 0) == Trial::Unported {
                        continue;
                    }
                    for k in 1..crate::state::keyword::COUNT as i16 {
                        l.try_kind(act::KEYWORD_SELECTION, slot, k);
                    }
                }
            }
        }
        StepId::ApothecaryMultiple => {
            // The apothecaries dialog (`apothecary_multiple::command`): USE_APOTHECARY yes or no
            // for a player of the step's results (the oracle tries every slot), and the
            // dialog's decline for all (ACKNOWLEDGE).
            use crate::steps::multi_block::apothecary_multiple as am;
            // (m37 r15) The step with its continuation (results past the third).
            let w = am::W::of_stack(e, &m.stack);
            let e = &w;
            // (m37 r12) The RAISE_DEAD position question: a position of the raising team's
            // candidates (as the single step's), nothing else.
            if let Some(q) = am::regen_question(&ctx.pos, e) {
                // (m37 r13) A failed Regeneration's question: the re-roll offer of one player
                // (the re-roll answers), else the inducement dialogs: the type (none: the team
                // re-roll) with a player asked about, or with none (the decline).
                let (ty, bits) = match q {
                    am::RegenAsk::Offer(_) => {
                        l.rerolls();
                        (None, 0)
                    }
                    am::RegenAsk::Inducement(ty, i) => (Some(ty), 1u8 << i),
                    am::RegenAsk::Several(ty, bits) => (Some(ty), bits),
                };
                if let Some(ty) = ty {
                    for i in 0..am::MAX {
                        if bits >> i & 1 != 0 {
                            if let Some(r) = am::result(e, i) {
                                l.try_kind(act::USE_INDUCEMENT, ty, r.defender as i16 + 1);
                            }
                        }
                    }
                    l.try_kind(act::USE_INDUCEMENT, ty, 0);
                    l.try_kind(act::ACKNOWLEDGE, 0, 0);
                }
            } else if e.phase & am::PH_RAISE_ASKED != 0 {
                let t = am::raising_team(&ctx.pos, e);
                for a in 0..ctx.pos.players.raise().n[t] as i16 {
                    l.try_kind(act::POSITION_SELECTION, a, (t == 0) as i16);
                }
            } else if let Some((player, keywords)) = am::keyword_question(&ctx.pos, e) {
                // The keyword question of Getting Even (`am::keyword_question`): the dialog
                // names one player and offers his keywords; nothing else is answered there.
                for k in 0..crate::state::keyword::COUNT as i16 {
                    if keywords >> k & 1 != 0 {
                        l.try_kind(act::KEYWORD_SELECTION, player as i16, k);
                    }
                }
            } else {
                let held = |slot: i16| (0..am::MAX).any(|i| am::result(e, i).is_some_and(|r| r.defender as i16 == slot));
                for slot in 0..SLOTS as i16 {
                    if direct && !held(slot) {
                        continue;
                    }
                    l.try_kind(act::USE_APOTHECARY, slot, 0);
                    l.try_kind(act::USE_APOTHECARY, slot, 1);
                }
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
                // (m37 r12) The Bretonnian Pastries the dialog offers (`am::PH_OFFER`): the
                // answer names them and the player (slot + 1).
                for i in 0..am::MAX {
                    if am::offered(e, i) {
                        if let Some(r) = am::result(e, i) {
                            l.try_kind(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES, r.defender as i16 + 1);
                        }
                    }
                }
            }
        }
        StepId::Intercept => {
            l.yes_no(act::INTERCEPT);
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            // (m37 r10) The dialog's interception skill (Yoink), named with the interceptor
            // picked: tried for every player (the step takes a candidate only).
            let thrower = ctx.pos.g.thrower;
            if thrower != NO_SLOT && ctx.pos.g.turn_mode == crate::enums::TurnMode::Interception && !ctx.pos.g.interceptor_chosen {
                if let Some(s) = crate::steps::pass_steps::intercept::dialog_skill(&ctx.pos, thrower) {
                    for t in 0..SLOTS as u8 {
                        l.try_kind(act::INTERCEPT_WITH_SKILL, t as i16, s as i16);
                    }
                }
            }
            l.rerolls();
        }
        StepId::PickUp => {
            // The dialog rule: at the re-roll offer of a failed pick-up the re-roll answers
            // only (the step takes a pick-up choice there too, but no dialog offers it).
            if !crate::steps::pick_up::re_roll_wait(e) {
                l.yes_no(act::PICK_UP_CHOICE);
            }
            l.rerolls();
        }
        StepId::Trickster => {
            // The dialog rule: three dialogs, told apart by the step's own words (the step
            // takes the other answers at each, as the engine does, but no dialog offers them).
            use crate::steps::trickster::{wait, WAIT_PICK_UP, WAIT_SQUARE};
            let w = wait(e);
            if w == WAIT_SQUARE {
                // (m37 r10) The dialog offers the eligible squares, the move squares the step
                // set; another square re-runs the step, which saves TRICKSTER as the mode to go
                // back to and hands the turn back twice (the engine's own path: no dialog offers
                // it). Listed, the guided self-play kept TRICKSTER past the step and stopped
                // with an empty stack (gnome v imperial_nobility 61042, 61056, 61065, 61072,
                // 61076).
                let n = ctx.pos.move_squares.as_slice().len();
                for i in 0..n {
                    let c = ctx.pos.move_squares.as_slice()[i].c;
                    l.try_kind(act::TRICKSTER_MOVE, c.pack(), 0);
                }
                // (12-30, accepted_codes) The client's END_MOVE: CLIENT_END_TURN in the mode
                // TRICKSTER (TricksterLogicModule :58-61), the trickster stays where he is.
                l.try_kind(act::END_TURN, 0, 0);
            } else if w == WAIT_PICK_UP {
                l.yes_no(act::PICK_UP_CHOICE);
            } else if direct {
                // `trickster::command` reads USE_SKILL's answer, not the skill it names: one
                // trial per answer stands for every skill (the oracle tries each).
                l.skill_uses_any_name();
            } else {
                l.skill_uses_all();
            }
        }
        StepId::HitAndRun => {
            l.squares_near(act::HIT_AND_RUN, acting_at, 1);
            // (12-30, accepted_codes) The decline: the client's HIT_AND_RUN action button sends
            // CLIENT_END_TURN (HitAndRunLogicModule :46-49), which the step takes (bb2025
            // StepHitAndRun :103-107). SELECT_NONE was listed before: a command the step does
            // not read, which waited again unchanged.
            l.try_kind(act::END_TURN, 0, 0);
        }
        StepId::Swoop => {
            // The dialog rule (12-27): while the direction re-roll is offered (the team re-roll
            // asked, not answered yet) the engine's dialog is the re-roll dialog alone; the
            // step would also take a new swoop square there (skill_dir: 2 decisions, 780
            // off-dialog codes).
            use crate::steps::swoop::{FLAGS, F_RE_ROLLED, F_SOURCE_TEAM};
            if e.p[FLAGS] & (F_SOURCE_TEAM | F_RE_ROLLED) == F_SOURCE_TEAM {
                l.rerolls();
            } else {
                l.squares(act::SWOOP);
                l.skill_uses_all();
                l.rerolls();
            }
        }
        StepId::PlaceBall => {
            // The dialog rule: the Safe Pair of Hands question (ASK) is a skill dialog, the
            // square choice (SELECT) the square dialog; the step reads its phase word.
            use crate::steps::place_ball::{ASK, PHASE, SELECT};
            let phase = e.p[PHASE];
            if phase != ASK {
                l.squares(act::PLACE_BALL_SQUARE);
            }
            if phase != SELECT {
                l.skill_uses_all();
            }
        }
        // StepRaidingParty (m34, the dialog rule): without a team-mate the RAIDING_PARTY player
        // choice (the movable team-mates, or nobody); with one the square choice alone.
        StepId::RaidingParty => {
            use crate::steps::raiding_party::{find_players, PLAYER};
            if e.p[PLAYER] == 0 {
                let team = if acting == NO_SLOT { 0 } else { find_players(&ctx.pos, acting) };
                let base = if ctx.pos.g.home_playing { 0 } else { TEAM_SLOTS };
                for i in 0..TEAM_SLOTS {
                    if team >> i & 1 != 0 {
                        l.try_kind(act::SELECT_PLAYER, (base + i) as i16, 0);
                    }
                }
                l.try_kind(act::SELECT_NONE, 0, 0);
            } else {
                l.squares(act::RAIDING_PARTY_TARGET);
            }
        }
        StepId::InitPunt => {
            l.squares(act::PUNT);
            l.yes_no(act::PUNT_TO_CROWD);
            // (12-30, accepted_codes) At the square wait the client is in its PUNT state, a
            // MoveLogicModule (PuntLogicModule :27, END_MOVE :163): the end of the action and
            // of the turn, both taken by bb2025 StepInitPunt (:76-91). Not at the punt-to-crowd
            // question (a dialog).
            if e.phase & crate::steps::punt_steps::init_punt::PH_CROWD_SET != 0 {
                l.ends();
            }
        }
        StepId::BloodLust => {
            for v in 0..4 {
                l.try_kind(act::BLOODLUST_ACTION, v, 0);
            }
            l.rerolls();
        }
        StepId::AnimalSavagery => {
            // The dialog rule: while the step holds a target list (the engine's PlayerChoice
            // of mode ANIMAL_SAVAGERY) its targets only; at its other waits (the re-roll
            // offer, the Primal Savagery question) the re-roll and skill answers, no target
            // (the step would take one, as the engine does, but no dialog offers it).
            if let Some(targets) = crate::steps::animal_savagery::choice_targets(&ctx.pos, e) {
                for slot in 0..SLOTS as u8 {
                    if targets >> slot & 1 != 0 {
                        l.try_kind(act::SAVAGERY_TARGET, slot as i16, 0);
                    }
                }
            } else if crate::steps::animal_savagery::primal_question(&ctx.pos, e) {
                // (m34) The Primal Savagery question: the skill-use dialog of the lash-out
                // skill, yes or no.
                let slot = ctx.pos.acting.slot;
                if let Some(Some(s)) = crate::reroll::only_skill_with(&ctx.pos, slot, prop::CAN_LASH_OUT_AGAINST_OPPONENTS) {
                    l.try_kind(act::USE_SKILL, 0, s as i16);
                    l.try_kind(act::USE_SKILL, 1, s as i16);
                }
            } else {
                // (m34) The re-roll offer: the re-roll dialog alone.
                l.rerolls();
            }
        }
        // The purchases (an iterator in the design, L10): not enumerated.
        StepId::Setup => {
            // Direct: every player of the setting-up team in the reserve or on the pitch, to
            // every free square of the team's half (the command's square is in the home
            // team's frame, `setup_player`). The formation is checked at the confirm.
            let home = ctx.pos.g.home_playing;
            // The free squares of the half do not depend on the player: found once.
            let (free, nfree) = free_half_squares(&ctx.pos, home);
            for slot in 0..SLOTS as u8 {
                if is_home_slot(slot) != home {
                    continue;
                }
                let Some(st) = ctx.pos.board.state(slot) else { continue };
                if !(st.base() == crate::pstate::RESERVE || ctx.pos.board.coord(slot).is_on_pitch()) {
                    continue;
                }
                l.put_placements(slot, &free[..nfree]);
            }
            // Back to the reserve (`setup_player` with a box square: the player becomes a
            // RESERVE): each player of the team on the pitch, to the first free row of the
            // team's reserve box (the rows are alike; one code a player).
            let mut row = None;
            for y in 0..RESERVE_ROWS as i8 {
                let c = Coord::new(crate::geom::RSV_HOME_X, y);
                let mapped = if home { c } else { c.transform() };
                if ctx.pos.board.player_at(mapped) == NO_SLOT {
                    row = Some(y);
                    break;
                }
            }
            if let Some(y) = row {
                for slot in 0..SLOTS as u8 {
                    if is_home_slot(slot) == home && on_pitch(&ctx.pos, slot) {
                        l.put_kind(act::PLACE_PLAYER, slot as i16, Coord::new(crate::geom::RSV_HOME_X, y).pack());
                    }
                }
            }
            // (m37 r22) The confirm by the setup check: `setup::command` sets END_SETUP and runs
            // the step; a setup `check_setup` finds illegal clears it and waits again, the
            // position and the entry as they were (refused); a legal one hands the play over
            // (`home_playing` flips: the position changed, and nothing after it is unported in
            // an entered game). A waiting Setup has players (a team without any ends the setup
            // without a command). Listed without the trial (debug builds and the oracle try it).
            if direct {
                let legal_setup = crate::steps::setup::check_setup(&ctx.pos, home, 0);
                l.put_alike(Action::new(act::CONFIRM_SETUP, 0, 0), if legal_setup { Trial::Accepted } else { Trial::Refused });
            } else {
                l.try_kind(act::CONFIRM_SETUP, 0, 0);
            }
        }
        // (Both arms direct in the oracle too: the soundness check tries every code.)
        StepId::Mvp => {
            // StepMvp: the nominating team (home while it has choices open) names
            // min(mvpNominations, eligible) of its eligible players (`find_eligible_player_ids`:
            // not a star, mercenary or infamous staff, not dead or missing), any set of them; the
            // step takes any non-empty list.
            use crate::steps::end_game::mvp;
            // (m37 r10) The engine's wait without a prompt (a nominating team with one eligible
            // player or none): nothing is listed.
            if e.phase & mvp::PH_PARKED != 0 {
                return Status::Listed;
            }
            let pos = &ctx.pos;
            let home = e.p[mvp::HOME_CHOICES] < e.p[mvp::HOME_MVPS];
            let t = !home as usize;
            let eligible = mvp_eligible(pos, t);
            // The dialog asks for k = min(mvpNominations, eligible) players (StepMvp's
            // DialogPlayerChoiceParameter, PlayerChoiceMode.MVP, min = max = k): its answers are
            // the sets of exactly k players. (12-29) The step takes any non-empty list, but the
            // client sends only those; the other sizes are `client_never_sends` (before: every
            // set of 1 to k players, which overflowed past 16 eligible).
            let k = (pos.g.mvp_nominations.max(0) as u32).min(eligible.count_ones());
            if k > 0 {
                // (12-29) Past 17 eligible the sets do not fit: the first CAP of them in the
                // set order, the list marked truncated (the choice moves SPP only).
                let r = match l.put_subsets(act::MVP_NOMINATION, t as u32, 0, eligible, Some(k)) {
                    Subsets::Full => l.put_first_subsets(act::MVP_NOMINATION, t as u32, 0, eligible, k),
                    r => r,
                };
                match r {
                    Subsets::Listed => {}
                    Subsets::Full => l.overflow = true,
                    Subsets::Unencodable => return Status::Unsupported(step),
                }
            }
        }
        StepId::PickMeUp => {
            // StepPickMeUp: any set of the players left to pick up (the team that is not
            // playing), the empty set included.
            use crate::steps::pick_me_up::PLAYERS;
            let left = e.p[PLAYERS] as u16 as u32 | (e.p[PLAYERS + 1] as u16 as u32) << 16;
            let team = ctx.pos.g.home_playing as u32;
            match l.put_subsets(act::PICK_ME_UP, team, 0, left, None) {
                Subsets::Listed => {}
                Subsets::Full => l.overflow = true,
                Subsets::Unencodable => return Status::Unsupported(step),
            }
        }
        // The Tentacles player's re-roll offer after a failed roll (`tentacles::offer_waiting`):
        // the re-roll answers only (the dialog names the Tentacles player, the game's defender).
        StepId::Tentacles if crate::steps::tentacles::offer_waiting(e) => l.rerolls(),
        StepId::CatchScatterThrowIn if crate::steps::catch_scatter_throw_in::choice_candidates(&ctx.pos, e).is_some() => {
            // The dialog rule: the open catch choice (the engine's PlayerChoice of the diving
            // catch) offers the asked team's candidates or nobody.
            let set = crate::steps::catch_scatter_throw_in::choice_candidates(&ctx.pos, e).unwrap_or(0);
            l.try_kind(act::SELECT_NONE, 0, 0);
            for slot in 0..SLOTS as u8 {
                if set >> slot & 1 != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
        }
        StepId::SteadyFooting => {
            // The dialog rule: with the re-roll offer open (the re-rolled action STEADY_FOOTING
            // and the team re-roll recorded) the re-roll dialog: the re-roll answers only; else
            // the skill-use question.
            use crate::steps::steady_footing::{ANSWER, RR_ACTION, RR_SOURCE};
            let w = e.p[ANSWER];
            l.rerolls();
            if !(w & RR_ACTION != 0 && w & RR_SOURCE != 0) {
                l.skill_uses();
            }
        }
        StepId::EndBlocking => {
            // As every other wait, but the player answer (the Pile Driver choice) names a
            // knocked-down player only, as the engine's PlayerChoice of mode PILE_DRIVER does.
            l.rerolls();
            l.skill_uses();
            let set = crate::steps::end_blocking::pile_driver_candidates(e);
            for slot in 0..SLOTS as u8 {
                if set >> slot & 1 != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
        }
        StepId::DivingTackle => {
            // The dialog rule: the engine's PlayerChoice of mode DIVING_TACKLE offers the
            // eligible diving tacklers (`find_eligible_diving_tacklers`) or nobody.
            use crate::steps::diving_tackle::{FROM, TO};
            l.try_kind(act::SELECT_NONE, 0, 0);
            if e.p[FROM] != 0 {
                let from = crate::steps::word_sq(e.p[FROM]);
                let to = if e.p[TO] == 0 { from } else { crate::steps::word_sq(e.p[TO]) };
                let set = crate::moves::eligible_diving_tacklers(&ctx.pos, from, to);
                for slot in 0..SLOTS as u8 {
                    if set >> slot & 1 != 0 {
                        l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                    }
                }
            }
        }
        StepId::Shadowing | StepId::Tentacles => {
            // The player choice (SHADOW_CHOICE, `b` 0 Shadowing, 1 Tentacles): nobody or a
            // player of the other team next to the square left. The dialog rule: only the
            // players the engine's PlayerChoice offers (the steps' own search; the step takes
            // any player, as the engine does). The oracle keeps the same filter (a dialog rule,
            // not a direct-list shortcut).
            let tentacles = step == StepId::Tentacles;
            let b = tentacles as i16;
            l.try_kind(act::SHADOW_CHOICE, crate::steps::NO_PLAYER, b);
            let from_word = if tentacles { e.p[crate::steps::tentacles::FROM] } else { e.p[crate::steps::shadowing::FROM] };
            let from = crate::steps::word_sq(from_word);
            for slot in 0..SLOTS as u8 {
                if !(on_pitch(&ctx.pos, slot) && acting != NO_SLOT && is_home_slot(slot) != is_home_slot(acting)) {
                    continue;
                }
                let offered = from_word != 0
                    && ctx.pos.board.coord(slot).is_adjacent(from)
                    && if tentacles {
                        crate::steps::tentacles::is_holder(&ctx.pos, acting, slot)
                    } else {
                        crate::steps::shadowing::is_shadower(&ctx.pos, acting, slot)
                    };
                if offered {
                    l.try_kind(act::SHADOW_CHOICE, slot as i16, b);
                }
            }
        }
        StepId::GettingEven => l.rerolls(),
        StepId::InitThrowTeamMate => {
            // First the team-mate to throw, then the square (the acting player's frame).
            use crate::steps::init_throw_team_mate::THROWN;
            if e.p[THROWN] == 0 {
                for slot in 0..SLOTS as u8 {
                    if slot != acting && on_pitch(&ctx.pos, slot) && acting != NO_SLOT && is_home_slot(slot) == is_home_slot(acting) {
                        l.try_kind(act::THROW_TEAM_MATE, slot as i16, ctx.pos.board.coord(slot).pack());
                    }
                }
            } else {
                use crate::steps::init_throw_team_mate::{FLAGS, F_END_PLAYER_ACTION, F_END_TURN, PH_TARGET, TARGET};
                let thrown = e.p[THROWN] - 1;
                let home = acting == NO_SLOT && ctx.pos.g.home_playing || acting != NO_SLOT && is_home_slot(acting);
                // `init_throw_team_mate::command` holds the square as the target and runs the
                // step: a square out of the thrower's range sets the pass coordinate and waits
                // (taken unless the step holds that target and coordinate already); one in range
                // goes on with the throw (tried).
                let from = if acting == NO_SLOT { Coord::NONE } else { ctx.pos.board.coord(acting) };
                let waits = direct && e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) == 0;
                // A square in range: the step ends and the throw's sequence runs. Up to the
                // throw itself (StepThrowTeamMate, the first step that reads the square, as
                // `pass_coordinate`, and only for its distance band, Quick or Short) every step
                // runs alike for every square. A trial that stops there (at the throw's re-roll
                // offer, or at a decision of the activation before it) stands for every square of
                // its band.
                let mut band: [Option<Trial>; 2] = [None, None];
                // A band whose trial goes past the throw: its run up to the throw, once
                // ([`throw_snapshot`]; `false` once tried without one), for the rest of the run
                // of each square ([`trial_from_throw`]; debug builds try every square itself).
                let mut snap: [Option<(Machine<Action>, Ctx<D>)>; 2] = [None, None];
                let mut snap_tried = [false; 2];
                // (m37 r22) The held square (out of range, the step's target and pass
                // coordinate already): read once.
                let held_sq = if e.phase & PH_TARGET != 0 && ctx.pos.g.pass_coordinate == Coord::unpack(e.p[TARGET]) {
                    ctx.pos.g.pass_coordinate
                } else {
                    Coord::NONE
                };
                let thrown_ok = (0..SLOTS as i16).contains(&thrown);
                for i in 0..SQUARES {
                    let c = Coord::from_index(i);
                    // (m37 r22) The band by the distance table ([`ttm_band`]); a square whose
                    // verdict is known (out of range, or a settled band) is written as its code
                    // (`slot_form`, the framed square) without building the command; debug
                    // builds build it and check the code and the verdict (`put_alike`).
                    if waits && thrown_ok {
                        let band_of = ttm_band(from, c);
                        let known = match band_of {
                            TTM_OUT => Some(if c == held_sq { Trial::Refused } else { Trial::Accepted }),
                            d => band[d as usize],
                        };
                        if let Some(t) = known {
                            let fi = if home { i } else { (FIELD_WIDTH_U - 1 - c.x as usize) * FIELD_HEIGHT_U + c.y as usize };
                            let code = slot_form(act::THROW_TEAM_MATE, thrown as u32, fi as u32, 0);
                            if cfg!(debug_assertions) {
                                let framed = if home { c } else { c.transform() };
                                let a = Action::new(act::THROW_TEAM_MATE, thrown, framed.pack());
                                debug_assert_eq!(encode(&a), Some(code));
                                debug_assert_eq!(crate::passing::ttm_distance(from, c).map_or(TTM_OUT, |d| d as u8), band_of);
                                l.put_alike(a, t);
                            } else if t == Trial::Accepted {
                                l.put(code);
                            }
                            continue;
                        }
                    }
                    let framed = if home { c } else { c.transform() };
                    let a = Action::new(act::THROW_TEAM_MATE, thrown, framed.pack());
                    match (waits, crate::passing::ttm_distance(from, c)) {
                        (true, None) => {
                            let held = e.phase & PH_TARGET != 0 && e.p[TARGET] == c.pack() && ctx.pos.g.pass_coordinate == c;
                            l.put_alike(a, if held { Trial::Refused } else { Trial::Accepted });
                        }
                        (true, Some(d)) if (d as usize) < band.len() => match band[d as usize] {
                            Some(t) => l.put_alike(a, t),
                            None => {
                                let d = d as usize;
                                if !snap_tried[d] {
                                    snap_tried[d] = true;
                                    snap[d] = throw_snapshot(l.m, l.ctx, a, c, l.s);
                                }
                                if let Some(sn) = &snap[d] {
                                    // (m37 r21) From the snapshot every square of the band runs
                                    // alike up to StepThrowTeamMate's first die (`start` reads
                                    // the square only for its distance band before its d6); a
                                    // trial stopped early there settles the band (debug builds
                                    // and the oracle try each square by `put_alike`).
                                    // A trial that drew a die (stopped there or not) passed that
                                    // first die alike for every square of the band: accepted, as
                                    // the early stop takes it (m37 r21b).
                                    let rolled_before = l.s.rolled;
                                    match l.take_from_throw(a, sn, c) {
                                        (t, true) => band[d] = Some(t),
                                        (Trial::Accepted, false) if direct && early_stop::EARLY_STOP_ALL && l.s.early && l.s.rolled != rolled_before => {
                                            band[d] = Some(Trial::Accepted);
                                        }
                                        _ => {}
                                    }
                                } else {
                                    // No snapshot: the run halted before the throw (a decision,
                                    // or the end of the turn after a die of the activation, e.g.
                                    // Always Hungry's team-mate eaten). A trial that drew a die
                                    // drew its first one alike for every square of the band
                                    // (nothing reads the square before StepThrowTeamMate's d6):
                                    // accepted, as the early stop takes it (m37 r21b).
                                    let rolled_before = l.s.rolled;
                                    match l.try_before_throw(a) {
                                        (t, true) => band[d] = Some(t),
                                        (Trial::Accepted, false) if direct && early_stop::EARLY_STOP_ALL && l.s.early && l.s.rolled != rolled_before => {
                                            band[d] = Some(Trial::Accepted);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        },
                        _ => {
                            l.try_(a);
                        }
                    }
                }
            }
            // (m38) Direct, the two ends are read as accepted: `init_throw_team_mate::command`
            // sets the flag and `execute` goes to the step's end label with END_PLAYER_ACTION or
            // END_TURN published (init_throw_team_mate.rs :63-97), whatever else the step holds,
            // so the action ends (the acting player changes). Debug builds and the oracle try
            // both (`put_alike`).
            if direct {
                l.put_alike(Action::new(act::END_PLAYER_ACTION, 0, 0), Trial::Accepted);
                l.put_alike(Action::new(act::END_TURN, 0, 0), Trial::Accepted);
            } else {
                l.ends();
            }
        }
        // StepWisdomOfTheWhiteDwarf (m34, the dialog rule): without a team-mate the WISDOM
        // player choice (the team-mates in reach); with one the skill choice (the skills of
        // the table he does not have).
        StepId::WisdomOfTheWhiteDwarf => {
            use crate::steps::wisdom_of_the_white_dwarf as wisdom;
            if e.p[wisdom::PLAYER] == 0 {
                let set = wisdom::choice_players(&ctx.pos);
                for slot in 0..SLOTS as u8 {
                    if set >> slot & 1 != 0 {
                        l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                    }
                }
            } else {
                for s in wisdom::choice_skills(&ctx.pos, e) {
                    l.try_kind(act::SELECT_SKILL, s as i16, 0);
                }
            }
        }
        StepId::EndTurn if crate::steps::end_turn::star_waiting(&ctx.pos, e).is_some() => {
            // The Star of the Show question (`end_turn::star_answer`): no and yes.
            l.try_kind(act::USE_SKILL, 0, SkillId::StarOfTheShow as i16);
            l.try_kind(act::USE_SKILL, 1, SkillId::StarOfTheShow as i16);
        }
        StepId::EndTurn => {
            // The argue-the-call and bribe answers: nobody, one player, or a set of the
            // secret-weapon players (`GETS_SENT_OFF_AT_END_OF_DRIVE`) of a team.
            for kind in [act::ARGUE_THE_CALL, act::USE_BRIBE] {
                l.try_kind(kind, 0, 0);
                for slot in 0..SLOTS as i16 {
                    if ctx.pos.board.state(slot as u8).is_some() {
                        l.try_kind(kind, slot + 1, 0);
                    }
                }
            }
            for team in 0..2u32 {
                let mut weapons = 0u32;
                for i in 0..TEAM_SLOTS {
                    let slot = (team as usize * TEAM_SLOTS + i) as Slot;
                    if ctx.pos.board.state(slot).is_some() && ctx.pos.players[slot as usize].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE) {
                        weapons |= 1 << i;
                    }
                }
                if weapons.count_ones() <= 8 {
                    for kind in [act::ARGUE_PLAYERS, act::BRIBE_PLAYERS] {
                        let first = l.buf.n;
                        match l.put_subsets(kind, team, 0, weapons, None) {
                            Subsets::Listed => l.filter_from(first),
                            Subsets::Full => {}
                            Subsets::Unencodable => return Status::Unsupported(step),
                        }
                    }
                }
            }
        }
        StepId::ApplyKickoffResult => {
            use crate::steps::kickoff::apply_kickoff_result::{eligible, selected};
            let pos = &ctx.pos;
            let home = pos.g.home_playing;
            let team = !home as u32;
            let elig = eligible(e);
            l.try_kind(act::END_TURN, 0, 0);
            l.try_kind(act::CONFIRM_SETUP, 0, 0);
            // (m37 r22) The player choice of a Charge or a Solid Defence outside the Solid
            // Defence turn mode: `apply_kickoff_result::command` reads SELECT_NONE as the empty
            // KICKOFF_CHOICE and SELECT_PLAYER of an eligible player as the KICKOFF_CHOICE of him
            // alone (the same `selected_word`, `choice_made` and turn mode; the choice of one
            // player has no `allowed` test, so for a Solid Defence that allows nobody it is
            // tried). So they share the verdicts of the two set classes of
            // `filter_kickoff_sets` (empty, valid non-empty), one trial a class
            // ([`Lister::try_alike`]: debug builds try each, the oracle tries every code).
            let sel_classes = {
                use crate::steps::kickoff::apply_kickoff_result::RESULT;
                use crate::steps::kickoff::result;
                let r = (e.p[RESULT] & 0xff) as i32;
                direct && elig != 0 && pos.g.turn_mode != crate::enums::TurnMode::SolidDefence && (r == result::CHARGE || r == result::SOLID_DEFENCE)
            };
            let single_ok = {
                use crate::steps::kickoff::apply_kickoff_result::{allowed, RESULT};
                (e.p[RESULT] & 0xff) as i32 != crate::steps::kickoff::result::SOLID_DEFENCE || allowed(e) >= 1
            };
            let mut class: [Option<Trial>; 2] = [None, None];
            if sel_classes {
                l.try_alike(Action::new(act::SELECT_NONE, 0, 0), &mut class[0]);
            } else {
                l.try_kind(act::SELECT_NONE, 0, 0);
            }
            let base = team as usize * TEAM_SLOTS;
            for i in 0..TEAM_SLOTS {
                if elig & 1 << i != 0 {
                    let a = Action::new(act::SELECT_PLAYER, (base + i) as i16, 0);
                    if sel_classes && single_ok && crate::steps::kickoff::apply_kickoff_result::selected_word(elig, 1 << i).is_some() {
                        l.try_alike(a, &mut class[1]);
                    } else {
                        l.try_(a);
                    }
                }
            }
            // The player sets of a Charge or Solid Defence choice: a set without a code (five or
            // more players across slot 12 and slot 20, `players_code`) makes the list
            // unsupported. (m37 bias self-play) Every set is listed: the eligible players are on
            // the pitch, eleven at most, so a Charge has 2,048 sets at most and a Solid Defence
            // (at most d3+3 of them, both modes in the Solid Defence turn mode) 2 × 1,486; they
            // fit in [`CAP`]. A list that does not fit overflows, never a cut list.
            // The mode (`b`) must be the result's (0 Solid Defence, 1 Charge) before the choice;
            // in the Solid Defence turn mode the command reads no mode. A Solid Defence choice
            // names at most `allowed` players (more is unported): only those sets are tried.
            {
                use crate::steps::kickoff::apply_kickoff_result::{allowed, RESULT};
                use crate::steps::kickoff::result;
                let r = (e.p[RESULT] & 0xff) as i32;
                let sd_mode = pos.g.turn_mode == crate::enums::TurnMode::SolidDefence;
                let solid = r == result::SOLID_DEFENCE;
                let modes: &[u32] = if sd_mode {
                    &[0, 1]
                } else if solid {
                    &[0]
                } else if r == result::CHARGE {
                    &[1]
                } else {
                    &[]
                };
                let max = if solid { (allowed(e).max(0) as u32).min(elig.count_ones()) } else { elig.count_ones() };
                if elig != 0 {
                    for &b in modes {
                        let first = l.buf.n;
                        let mut fit = true;
                        for k in 0..=max {
                            match l.put_subsets(act::KICKOFF_CHOICE, team, b, elig, Some(k)) {
                                Subsets::Listed => {}
                                Subsets::Full => fit = false,
                                Subsets::Unencodable => return Status::Unsupported(step),
                            }
                        }
                        if fit && direct && !sd_mode {
                            l.filter_kickoff_sets(first, elig, allowed(e), solid, &mut class);
                        } else if fit {
                            l.filter_from(first);
                        } else {
                            l.buf.n = first;
                            l.overflow = true;
                        }
                    }
                }
            }
            // A High Kick: the step sets an active player of the receiving (playing) team up
            // on any free square (CLIENT_SETUP_PLAYER, the step skipped; Java's client offers
            // the ball's square; inducement probe, 247 misses before this rule). The command
            // names the square in the home frame. A move to a free square always changes the
            // position: put.
            if pos.g.turn_mode == crate::enums::TurnMode::HighKick {
                for slot in 0..SLOTS as u8 {
                    if !(pos.is_active_team(slot) && on_pitch(pos, slot) && pos.board.state(slot).is_some_and(|s| s.is_active())) {
                        continue;
                    }
                    for i in 0..SQUARES {
                        let c = Coord::from_index(i);
                        if pos.board.player_at(c) == NO_SLOT {
                            let framed = if is_home_slot(slot) { c } else { c.transform() };
                            l.put_kind(act::PLACE_PLAYER, slot as i16, framed.pack());
                        }
                    }
                }
            }
            // The placements: a Quick Snap moves an eligible player one square; a Solid
            // Defence places a chosen player anywhere in the team's half (the home frame).
            // (A Quick Snap keeps no eligible set: its movers are the playing team's active
            // players on the pitch, inducement probe.)
            let movers = if pos.g.turn_mode == crate::enums::TurnMode::QuickSnap {
                let mut bits = elig;
                for i in 0..TEAM_SLOTS {
                    let slot = (base + i) as Slot;
                    if on_pitch(pos, slot) && pos.board.state(slot).is_some_and(|s| s.is_active()) {
                        bits |= 1 << i;
                    }
                }
                bits
            } else {
                selected(e)
            };
            // (m37 r22) The placements the step takes without a verdict to find, listed without
            // a trial (`put_alike`: debug builds try each, the oracle tries every code):
            // - a Quick Snap's move to a free square next to the mover while the step has moves
            //   left (`moved < allowed`, always so at a wait: the move that reaches `allowed`
            //   ends the kick-off): `handleQuickSnap` moves him (`setup_player`; the square is
            //   free and not his own, so nothing is unported) and runs the trap door and its
            //   apothecary before this step waits again: the position changed;
            // - a chosen player's placement in the Solid Defence turn mode (a Solid Defence
            //   result): `setup_player` to a free square of the half, which moves him, and the
            //   step waits: the position changed.
            let placed_alike = {
                use crate::steps::kickoff::apply_kickoff_result::{allowed, MOVED_SHIFT, RESULT, STATE, S_END_KICKOFF};
                use crate::steps::kickoff::result;
                let r = (e.p[RESULT] & 0xff) as i32;
                let moved = (e.p[STATE] >> MOVED_SHIFT & 15) as i32;
                direct
                    && match pos.g.turn_mode {
                        crate::enums::TurnMode::QuickSnap => r == result::QUICK_SNAP && e.p[STATE] & S_END_KICKOFF == 0 && moved < allowed(e),
                        crate::enums::TurnMode::SolidDefence => r == result::SOLID_DEFENCE,
                        _ => false,
                    }
            };
            for i in 0..TEAM_SLOTS {
                if movers & 1 << i == 0 {
                    continue;
                }
                let slot = (base + i) as Slot;
                let at = pos.board.coord(slot);
                if pos.g.turn_mode == crate::enums::TurnMode::QuickSnap {
                    for n in at.neighbours() {
                        if n.is_on_pitch() && pos.board.player_at(n) == NO_SLOT {
                            let framed = if home { n } else { n.transform() };
                            let a = Action::new(act::PLACE_PLAYER, slot as i16, framed.pack());
                            if placed_alike {
                                l.put_alike(a, Trial::Accepted);
                            } else {
                                l.try_(a);
                            }
                        }
                    }
                } else {
                    for x in 0..13i8 {
                        for y in 0..15i8 {
                            let c = Coord::new(x, y);
                            let mapped = if home { c } else { c.transform() };
                            if pos.board.player_at(mapped) == NO_SLOT {
                                let a = Action::new(act::PLACE_PLAYER, slot as i16, c.pack());
                                if placed_alike {
                                    l.put_alike(a, Trial::Accepted);
                                } else {
                                    l.try_(a);
                                }
                            }
                        }
                    }
                }
            }
        }
        StepId::Bribes => {
            // The argue / bribe answers naming nobody or the fouler (`slot + 1`). The dialog
            // rule: the argue question while the argue is unanswered, else the bribe question
            // (the step takes either answer at either wait, as the engine does); the dialog
            // names the fouler only (any other player is the step's "no", which 0 is).
            let kind = if crate::steps::bribes::state_of(e).argue_choice.is_none() { act::ARGUE_THE_CALL } else { act::USE_BRIBE };
            l.try_kind(kind, 0, 0);
            if acting != NO_SLOT {
                l.try_kind(kind, acting as i16 + 1, 0);
            }
        }
        // The Kick question of the kick-off scatter (before the roll, StepKickoffScatterRoll;
        // after it, StepKickoffScatterRollAskAfter): no or yes, for the kicker's skill that
        // reduces the kick distance.
        StepId::KickoffScatterRoll | StepId::KickoffScatterRollAskAfter => {
            let kicker_word = e.p[crate::steps::kickoff::scatter_roll::KICKER];
            let kicker = if kicker_word != 0 { ctx.pos.board.player_at(crate::steps::word_sq(kicker_word)) } else { NO_SLOT };
            if kicker != NO_SLOT {
                for &s in SkillId::ALL.iter() {
                    if ctx.pos.players[kicker as usize].has_skill(s) && crate::props::skill_props(s).has(prop::CAN_REDUCE_KICK_DISTANCE) {
                        l.try_kind(act::USE_SKILL, 0, s as i16);
                        l.try_kind(act::USE_SKILL, 1, s as i16);
                        break;
                    }
                }
            }
        }
        // The inducement window (StepInitInducement): a type to use, or none (the
        // acknowledgement).
        StepId::InitInducement => {
            l.try_kind(act::ACKNOWLEDGE, 0, 0);
            for t in 0..=crate::steps::init_inducement::ty::PLAGUE_DOCTOR {
                l.try_kind(act::USE_INDUCEMENT, t, 0);
            }
        }
        // StepWeatherMage (the dialog rule, 12-27): one option is the information dialog (the
        // acknowledgement); more, the weather dialog with the weathers of the sum and its ±2
        // neighbours. With the sum not known (a stack converted from the engine) every answer.
        StepId::WeatherMage => match crate::steps::weather_mage::offered(e) {
            Some((_, 1)) => {
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
            }
            Some((set, _)) => {
                for w in 0..crate::enums::Weather::COUNT as i16 {
                    if set & 1 << w != 0 {
                        l.try_kind(act::SELECT_WEATHER, w, 0);
                    }
                }
            }
            None => {
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
                for w in 0..crate::enums::Weather::COUNT as i16 {
                    l.try_kind(act::SELECT_WEATHER, w, 0);
                }
            }
        },
        // The wizard: a spell on a square (the home team's frame), or the acknowledgement.
        StepId::Wizard => {
            l.try_kind(act::ACKNOWLEDGE, 0, 0);
            l.wizard_spells();
        }
        // A prayer's player choice (the mode in `b`; nobody or a player) and the skill choice of
        // Intensive Training.
        // (12-30) Direct, by `prayer::command` (prayer.rs :227-307): a PRAYER_CHOICE of another
        // mode than the roll's dialog is unported (left out, `skip`); a SELECT_SKILL of a roll
        // other than Intensive Training runs `second_run` with the skill set, which reads no
        // skill then (NEXT_STEP), so the skills share one trial (`try_alike`). Intensive
        // Training's skills (`learn`) and the dialog's players are tried. Debug builds and the
        // oracle try every code.
        StepId::Prayer => {
            use crate::steps::prayer::{mode, roll, ROLL};
            let r = e.p[ROLL];
            let want = match r {
                roll::IRON_MAN => Some(mode::IRON_MAN),
                roll::KNUCKLE_DUSTERS => Some(mode::KNUCKLE_DUSTERS),
                roll::BLESSED_STATUE_OF_NUFFLE => Some(mode::BLESSED_STATUE_OF_NUFFLE),
                _ => None,
            };
            for b in 0..3 {
                let own = !direct || want == Some(b);
                for slot in core::iter::once(crate::steps::NO_PLAYER).chain((0..SLOTS as i16).filter(|&s| ctx.pos.board.state(s as u8).is_some())) {
                    let a = Action::new(act::PRAYER_CHOICE, slot, b);
                    if own {
                        l.try_(a);
                    } else {
                        l.skip(a);
                    }
                }
            }
            let mut alike = None;
            for s in 0..SkillId::COUNT as i16 {
                let a = Action::new(act::SELECT_SKILL, s, 0);
                if direct && r != roll::INTENSIVE_TRAINING {
                    l.try_alike(a, &mut alike);
                } else {
                    l.try_(a);
                }
            }
        }
        // The purchases (being unified on fast-core; an iterator in the design, L10).
        StepId::BuyInducements => return Status::Unsupported(step),
        // The Saboteur question: the command reads USE_SKILL of a skill that can sabotage a
        // blocker on a knock-down; any other answer runs the step again, which asks again
        // (the same state). Only those skills' answers are tried (they were 60 trials a
        // decision in the generic arm for 2 codes). (m37 r17) Not after the attacker's yes and
        // failed roll: the step run again rolls it again, so any command is a move (the
        // generic arm, as the oracle tries it).
        StepId::DropFallingPlayers if direct && !crate::steps::drop_falling_players::rerun_rolls(&ctx.pos, e) => {
            let mut seen = SkillSet([0; 4]);
            for slot in l.about() {
                if slot == NO_SLOT || slot as usize >= SLOTS {
                    continue;
                }
                for s in new_skills(&mut seen, ctx.pos.players[slot as usize].skills()) {
                    if crate::props::skill_props(s).has(prop::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN) {
                        l.try_kind(act::USE_SKILL, 0, s as i16);
                        l.try_kind(act::USE_SKILL, 1, s as i16);
                    }
                }
            }
        }
        // ── Round 5: the 12-26 merge's prompts (all tried; rare) ──
        // The Furious Outburst moves: the square (the first move: next to the target; the
        // second: within three squares of the acting player, `fo_squares`), the ends.
        StepId::FirstMoveFuriousOutburst => {
            let t = crate::steps::furious_outburst::selected(&ctx.pos);
            if t != NO_SLOT {
                l.squares_near(act::FURIOUS_OUTBURST_SQUARE, ctx.pos.board.coord(t), 1);
            }
            l.ends();
        }
        StepId::SecondMoveFuriousOutburst => {
            l.squares_near(act::FURIOUS_OUTBURST_SQUARE, acting_at, 3);
            l.ends();
        }
        // StepQuickBite: the skill-use answers of the property's skills, a candidate, nobody.
        // Every other command leaves the step too (a player outside the candidates is a no,
        // another command the engine's unhandled command): not listed, the "no" codes stand
        // for them.
        StepId::QuickBite => {
            let mut seen = SkillSet([0; 4]);
            for slot in 0..SLOTS as u8 {
                if on_pitch(&ctx.pos, slot) {
                    for _ in new_skills(&mut seen, ctx.pos.players[slot as usize].skills()) {}
                }
            }
            for s in SkillBits(seen, 0) {
                if crate::props::skill_props(s).has(prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH) {
                    l.try_kind(act::USE_SKILL, 0, s as i16);
                    l.try_kind(act::USE_SKILL, 1, s as i16);
                }
            }
            let ids = e.p[crate::steps::quick_bite::IDS];
            for w in [ids & 0x7f, ids >> 7 & 0x7f] {
                if w != 0 {
                    l.try_kind(act::SELECT_PLAYER, w - 1, 0);
                }
            }
            l.try_kind(act::SELECT_NONE, 0, 0);
        }
        // The multiple block's Dauntless / Foul Appearance re-roll dialog: declined (the step's
        // own re-rolled action, the other's, another), the acknowledgement. A re-roll used is
        // not ported.
        StepId::DauntlessMultiple | StepId::FoulAppearanceMultiple => {
            use crate::steps::multi_block::re_rolled;
            for r in [re_rolled::DAUNTLESS, re_rolled::FOUL_APPEARANCE, re_rolled::FOUL_APPEARANCE + 1] {
                l.try_kind(act::RE_ROLL_FOR_TARGET, r, 0);
            }
            l.try_kind(act::ACKNOWLEDGE, 0, 0);
        }
        // (m37 r8) StepDoubleStrength's Indomitable skill-use dialog (one Dauntless success):
        // either answer (the engine doubles on both: it does not read the flag).
        StepId::DoubleStrength => {
            // (m37 r12) Two players: the INDOMITABLE player choice. The engine waits there
            // without an agent prompt, so under the dialog rule nothing is listed.
            if crate::steps::multi_block::pair_len(e.p[crate::steps::multi_block::double_strength::PLAYERS]) == 2 {
                return Status::Listed;
            }
            l.try_kind(act::USE_SKILL, 0, SkillId::Indomitable as i16);
            l.try_kind(act::USE_SKILL, 1, SkillId::Indomitable as i16);
        }
        // StepBlockRollMultiple: a die for a roll's target (BLOCK_CHOICE_FOR_TARGET; a target
        // not among the rolls is the first open roll's, the same as BLOCK_CHOICE), a die for the
        // first open roll, the commands it does not read (run again); the re-rolls are not
        // ported.
        StepId::BlockRollMultiple => {
            use crate::steps::multi_block::block_roll_multiple::TARGET;
            for i in 0..3 {
                l.try_kind(act::BLOCK_CHOICE, i, 0);
                for r in 0..2 {
                    let w = e.p[TARGET + r] & 0x7f;
                    if w != 0 {
                        l.try_kind(act::BLOCK_CHOICE_FOR_TARGET, i, w - 1);
                    }
                }
            }
            l.try_kind(act::RE_ROLL_FOR_TARGET, crate::steps::multi_block::re_rolled::FOUL_APPEARANCE + 1, 0);
            l.try_kind(act::ACKNOWLEDGE, 0, 0);
        }
        // The overtime kick-off result choice: each of the eleven results.
        StepId::KickoffResultRoll => {
            use crate::steps::kickoff::result;
            for r in result::GET_THE_REF..=result::PITCH_INVASION {
                l.try_kind(act::KICKOFF_RESULT_CHOICE, r as i16, 0);
            }
        }
        // The penalty shoot-out: each coach's acknowledgement.
        StepId::PenaltyShootout => {
            l.try_kind(act::ACKNOWLEDGE, 0, 0);
        }
        // StepLookIntoMyEyes: the information dialog ("you may continue your action") takes the
        // acknowledgement (the step goes on with any command; the dialog sends ACKNOWLEDGE);
        // the re-roll offer after a failed roll takes the re-roll answers.
        StepId::LookIntoMyEyes => {
            if e.phase & crate::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK != 0 {
                l.try_kind(act::ACKNOWLEDGE, 0, 0);
            } else {
                l.rerolls();
            }
        }
        // StepRightStuff: the re-roll answers and the skill re-rolls of the thrown player, whom
        // `about` does not name (Halfling Luck, star slice). (The dialog rule: the ends,
        // SELECT_PLAYER and SELECT_NONE are gone; at the landing re-roll offer they were the
        // recorded re-roll again.) (m34) The landing's dialog is the re-roll dialog (reRollModifierChoice: the re-roll
        // answers and the skills it names as re-roll sources); its USE_SKILL answers, Swoop's
        // included, are gone: no dialog of the step sends them (skill_dir 243 / star 209
        // decisions; the agents never answered them).
        StepId::RightStuff => {
            l.rerolls();
            let w = e.p[crate::steps::right_stuff::THROWN];
            if w > 0 && ((w - 1) as usize) < SLOTS {
                let mut seen = SkillSet([0; 4]);
                for slot in l.about() {
                    if slot != NO_SLOT && (slot as usize) < SLOTS {
                        for _ in new_skills(&mut seen, ctx.pos.players[slot as usize].skills()) {}
                    }
                }
                for s in new_skills(&mut seen, ctx.pos.players[(w - 1) as usize].skills()) {
                    l.try_kind(act::USE_RE_ROLL, crate::reroll::named::skill(s) as i16, 0);
                }
            }
        }
        // StepPass (the dialog rule): three waits. The team re-roll offer (the re-rolled
        // action PASS with a source recorded) is the re-roll dialog: the re-roll answers only.
        // The Pass skill question (`pass_skill_offer`, no re-rolled action yet) and the Safe
        // Pass question are skill dialogs: USE_SKILL only (a re-roll answer there would decline
        // or use a re-roll nobody offered). StepHailMaryPass has the same three waits.
        StepId::Pass | StepId::HailMaryPass => {
            use crate::reroll::{action, action_of, source, source_of};
            let rr = if e.step == StepId::Pass {
                e.p[crate::steps::pass_steps::pass::RR]
            } else {
                e.p[crate::steps::pass_steps::hail_mary_pass::RR]
            };
            if action_of(rr, 0) == action::PASS && source_of(rr, 0) != source::NONE {
                l.rerolls();
            } else {
                l.skill_uses();
            }
        }
        // The steps whose one wait is the re-roll dialog (DialogReRollProperties: decline, the
        // sources it lists): the re-roll answers only. Their commands treat any other command
        // as the use of the recorded source (`_ => execute_step`), so the ends, a player or a
        // skill answer were duplicates of the re-roll no dialog sends. StepGoForIt's dialog
        // lists the skill that ignores the rush modifiers too (USE_SKILL of that skill).
        // BlockChainsaw (12-27, the merged engine's chainsaw re-roll offer): the re-roll dialog
        // only; the step re-runs on any command, so the catch-all listed ends, players and
        // skill uses there (star slice: 3 decisions).
        // StepGoForIt (m34, the dialog rule): the skill that ignores the rush modifiers is the
        // re-roll dialog's modifying skill while the offer is open (DialogReRollProperties: the
        // client sends its use only, `sendUseSkill(skill, true)`), else its own skill-use
        // dialog (yes or no, no re-roll answers); without it the re-roll dialog alone.
        StepId::GoForIt => match crate::steps::go_for_it::dialog(&ctx.pos, e) {
            (false, Some(s)) => {
                l.try_kind(act::USE_SKILL, 0, s as i16);
                l.try_kind(act::USE_SKILL, 1, s as i16);
            }
            (true, Some(s)) => {
                l.rerolls();
                l.try_kind(act::USE_SKILL, 1, s as i16);
            }
            (_, None) => l.rerolls(),
        },
        // UnchannelledFury (m34): the re-roll dialog, the catch-all listed the skill uses its
        // command takes as the recorded re-roll (star slice: 19 decisions); (m37 r10) or the
        // Fury of the Blood God dialog (`unchannelled_fury::re_roll_dialog`).
        StepId::BreatheFire
        | StepId::HypnoticGaze
        | StepId::PuntDirection
        | StepId::PuntDistance
        | StepId::Dauntless
        | StepId::BlockChainsaw
        | StepId::UnchannelledFury => {
            // StepDauntless waiting for the Indomitable question (status WAITING): the skill-use
            // dialog (star slice: 19 misses at 12-27); else the re-roll dialog.
            use crate::steps::dauntless::{STATE, STATUS_MASK, WAITING};
            if e.step == StepId::Dauntless && e.p[STATE] & STATUS_MASK == WAITING {
                l.try_kind(act::USE_SKILL, 0, SkillId::Indomitable as i16);
                l.try_kind(act::USE_SKILL, 1, SkillId::Indomitable as i16);
            } else if e.step == StepId::UnchannelledFury && !crate::steps::unchannelled_fury::re_roll_dialog(&ctx.pos, e) {
                // (m37 r10) The Fury of the Blood God skill-use dialog, yes or no.
                l.try_kind(act::USE_SKILL, 0, SkillId::FuryOfTheBloodGod as i16);
                l.try_kind(act::USE_SKILL, 1, SkillId::FuryOfTheBloodGod as i16);
            } else {
                l.rerolls();
            }
        }
        // The skill-dialog steps of the star players (m34, the dialog rule; the step takes
        // any command, but the engine's dialog offers these only). AutoGazeZoat and BlackInk:
        // the player choice of their targets, or nobody.
        StepId::AutoGazeZoat | StepId::BlackInk => {
            let set = if acting == NO_SLOT {
                0
            } else if step == StepId::AutoGazeZoat {
                crate::steps::auto_gaze_zoat::targets(&ctx.pos, acting)
            } else {
                crate::steps::black_ink::targets(&ctx.pos, acting)
            };
            for slot in 0..SLOTS as u8 {
                if set >> slot & 1 != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
            l.try_kind(act::SELECT_NONE, 0, 0);
        }
        // BalefulHex: the player choice (its targets, or nobody), then the re-roll dialog.
        StepId::BalefulHex => {
            if crate::steps::baleful_hex::chosen(e) == NO_SLOT {
                let set = if acting == NO_SLOT { 0 } else { crate::steps::baleful_hex::targets(&ctx.pos, acting) };
                for slot in 0..SLOTS as u8 {
                    if set >> slot & 1 != 0 {
                        l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                    }
                }
                l.try_kind(act::SELECT_NONE, 0, 0);
            } else {
                l.rerolls();
            }
        }
        // ThenIStartedBlastin: the re-roll dialog, or the target wait (the engine's candidates,
        // and the end of the turn the client's menu sends).
        StepId::ThenIStartedBlastin => {
            use crate::steps::then_i_started_blastin::blastin;
            if blastin::offer_wait(&ctx.pos, e) {
                l.rerolls();
            } else {
                let set = blastin::target_candidates(&ctx.pos);
                for slot in 0..SLOTS as u8 {
                    if set >> slot & 1 != 0 {
                        l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                    }
                }
                l.try_kind(act::END_TURN, 0, 0);
            }
        }
        // StepMoveDodge (the dialog rule): the re-roll dialog (DialogReRollProperties: decline,
        // accept) and, with two or more opposing Arm Bar players next to the square left, the
        // other coach's ARM_BAR player choice (DialogPlayerChoice of those players, at most one,
        // none allowed). The step takes either answer at either wait (a SELECT_NONE at the
        // offer declines it and cancels the Arm Bar; SELECT_PLAYER names anybody): only the
        // open dialog's answers are listed, the Arm Bar players and nobody at the Arm Bar wait
        // (`move_dodge::ARM_BAR_WAIT`), the re-roll answers at the offer.
        StepId::MoveDodge => {
            if prompt::arm_bar_wait(&ctx.pos, e) {
                let arm_bar = arm_bar_players(&ctx.pos, e);
                for slot in 0..SLOTS as u8 {
                    if arm_bar & 1 << slot != 0 {
                        l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                    }
                }
                l.try_kind(act::SELECT_NONE, 0, 0);
            } else {
                l.rerolls();
            }
        }
        // (m37 r9) StepJump waiting for the opposing coach's Diving Tackle player choice (the
        // dialog rule): the eligible jump tacklers (`find_eligible_jump_tacklers`) or nobody.
        // Its other waits keep the catch-all below.
        StepId::Jump if crate::steps::jump::waiting_for_diving_tackle(e) => {
            l.try_kind(act::SELECT_NONE, 0, 0);
            let (from, to) = crate::steps::jump::jump_squares(&ctx.pos, e);
            let set = crate::steps::jump::eligible_jump_tacklers(&ctx.pos, from, to);
            for slot in 0..SLOTS as u8 {
                if set >> slot & 1 != 0 {
                    l.try_kind(act::SELECT_PLAYER, slot as i16, 0);
                }
            }
        }
        // The re-roll and skill-use prompts and every other waiting step: the answers their
        // commands read.
        _ => {
            l.rerolls();
            l.skill_uses();
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
            // (m37 r11) StepJump at the re-roll modifier choice: its option of Swift as the
            // Breeze (`jump::modifier_option`).
            if e.step == StepId::Jump {
                if let Some(skill) = crate::steps::jump::modifier_option(&ctx.pos, e) {
                    l.try_kind(act::RE_ROLL_MODIFIER_CHOICE, skill as i16, 0);
                }
            }
        }
    }
    if l.overflow {
        Status::Overflow
    } else {
        Status::Listed
    }
}

// ── The search agent's entry points on a `Game` ─────────────────────────────────────────
//
// Here and not in `game.rs`, so that the game module does not depend on the generator.

impl<D: Dice + Clone> crate::game::Game<D> {
    /// Every legal action at the game's decision, in `buf` ([`legal`] on the game's machine and
    /// position). [`Status::NoDecision`] when the game is over, stopped or unported.
    #[inline]
    pub fn legal(&self, buf: &mut LegalBuf, s: &mut Scratch) -> Status {
        if !self.status().is_decision() {
            buf.n = 0;
            buf.unported = 0;
            buf.trials = 0;
            buf.truncated = false;
            return Status::NoDecision;
        }
        legal(self.machine(), self.ctx(), buf, s)
    }

    /// Applies a code of `buf`'s last list (made by [`crate::game::Game::legal`] on this game)
    /// on the game's own dice: [`decode`], then [`crate::game::Game::apply`].
    #[inline]
    pub fn apply_code_own(&mut self, code: Code, buf: &LegalBuf, fx: &mut Fx) -> crate::game::Status {
        self.apply(decode(code, buf), fx)
    }
}

impl crate::game::Game<crate::dice::SeededDice> {
    /// Applies a code of `buf`'s last list (made by [`crate::game::Game::legal`] on this game)
    /// on the dice of `seed`: [`decode`], then [`crate::game::Game::apply_seeded`]. The same
    /// game, code and seed give the same game.
    #[inline]
    pub fn apply_code(&mut self, code: Code, buf: &LegalBuf, seed: u64, fx: &mut Fx) -> crate::game::Status {
        self.apply_seeded(decode(code, buf), seed, fx)
    }
}

/// `bb2025 AgilityMechanic.minimumRollDodge` as the route search computes it
/// (`mde::find_routes`: the tackle zones on `to` unless the player ignores them when dodging,
/// Prehensile Tail markers on `from`, Two Heads, Titchy; no Diving Tackle and no Break Tackle,
/// which the search does not foresee). The search reads it from `routes::DodgeTable`; this
/// per-square scan is the reference of its test.
#[cfg(test)]
pub(crate) fn route_dodge_minimum(pos: &Position, from: Coord, to: Coord) -> i32 {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let opp_home = !is_home_slot(slot);
    let mut sum: i32 = 0;
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        sum += opponents_next_to(pos, opp_home, to, |s| !pos.players[s as usize].has_prop(prop::HAS_NO_TACKLEZONE_FOR_DODGING));
    }
    if opponents_next_to(pos, opp_home, from, |s| pos.players[s as usize].has_prop(prop::MAKES_DODGING_HARDER)) > 0 {
        sum += 1;
    }
    let every_turn = |s: SkillId| SkillSet(crate::props::SKILLS_USABLE_EVERY_TURN).has(s);
    for s in [SkillId::TwoHeads, SkillId::Titchy] {
        if p.has_skill(s) && every_turn(s) {
            sum -= 1;
        }
    }
    // Break Tackle: an optional modifier on the newest revision (OPTIONAL_DODGE_MODIFIERS, the
    // coach selects it at the dodge); the search, like the policy's, does not select it.
    (p.stats[crate::state::stat::AG] as i32 + sum).max(2)
}

/// Players of the home (or away) team with tackle zones next to `c` for which `want` holds.
#[cfg(test)]
fn opponents_next_to(pos: &Position, home_team: bool, c: Coord, want: impl Fn(Slot) -> bool) -> i32 {
    let mut n = 0;
    for t in c.neighbours() {
        if !t.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(t);
        if s != NO_SLOT && is_home_slot(s) == home_team && pos.board.state(s).is_some_and(|st| st.has_tacklezones()) && want(s) {
            n += 1;
        }
    }
    n
}

/// Whether a player of the home (or away) team with a tackle zone stands next to `c`.
#[cfg(test)]
pub(crate) fn marked(pos: &Position, home_team: bool, c: Coord) -> bool {
    opponents_next_to(pos, home_team, c, |_| true) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        let cases = [
            Action::new(act::ACTIVATE, 3, PlayerAction::Blitz as i16),
            Action::new(act::ACTIVATE_BLOCK, 40, crate::steps::NO_PLAYER),
            Action::new(act::ACTIVATE_BLOCK, 40, 7),
            Action::new(act::ACTIVATE_WITH_TARGET, 2, PlayerAction::Pass as i16 | 9 << 8 | act::FIRED),
            Action::new(act::PUSH_TO, Coord::new(25, 14).pack(), 0),
            Action::new(act::PLACE_PLAYER, 63, Coord::new(0, 0).pack()),
            Action::new(act::USE_RE_ROLL, crate::reroll::named::NO_SOURCE as i16, 0),
            Action::new(act::USE_SKILL, 1, SkillId::Dodge as i16),
            Action::new(act::END_TURN, 0, 0),
            Action::new(act::USE_APOTHECARY, 33, 1 | 2 << 1),
        ];
        let buf = LegalBuf::new();
        for a in cases {
            let c = encode(&a).expect("encodable");
            assert_eq!(decode(c, &buf), a, "{a:?}");
            assert_eq!(kind_of(c), a.kind);
        }
        assert_eq!(encode(&Action::new(act::MOVE, 0, 0)), None);
        let mut mvp = Action::new(act::MVP_NOMINATION, 0, 0);
        mvp.path = crate::steps::pick_me_up::selection(&[45]).unwrap();
        assert_eq!(decode(encode(&mvp).unwrap(), &buf), mvp);
    }

    /// (m37 r22) `put_subsets` lists every subset of the eligible players (of one size, or
    /// all), in increasing order of the set: for eligible players a run from the first slot (the
    /// sets written straight) and for others (the positions spread over the eligible bits).
    #[test]
    fn player_sets_list_every_subset_in_order() {
        use crate::dice::SeededDice;
        use crate::stack::{Entry, Stack};
        let ctx = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        let m: Machine<Action> = Machine::at_decision(Stack::new(), Entry::new(StepId::Mvp));
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        for n in 0..=16u32 {
            let run = if n == 0 { 0 } else { (1u32 << n) - 1 };
            for elig in [run, run << 1, run << 3 & 0xfffff, 0b1011_0110_1101 & run] {
                let sizes: Vec<Option<u32>> =
                    if elig.count_ones() <= 12 { vec![None] } else { vec![] }.into_iter().chain((0..=elig.count_ones().min(5)).map(Some)).collect();
                for size in sizes {
                    buf.n = 0;
                    let mut l = Lister { m: &m, ctx: &ctx, buf: &mut buf, s: &mut s, overflow: false, direct: true, searched: None, route_block: None, step: StepId::Mvp };
                    assert!(l.put_subsets(act::MVP_NOMINATION, 1, 0, elig, size) == Subsets::Listed, "{elig:b} {size:?}");
                    // The subsets of `elig` in increasing order (`x - elig & elig` steps to the next).
                    let mut want: Vec<Code> = Vec::new();
                    let mut x = 0u32;
                    loop {
                        if size.is_none_or(|k| x.count_ones() == k) {
                            want.push(players_form(act::MVP_NOMINATION, 1, 0, x));
                        }
                        if x == elig {
                            break;
                        }
                        x = x.wrapping_sub(elig) & elig;
                    }
                    assert_eq!(buf.as_slice(), &want[..], "{elig:b} {size:?}");
                }
            }
        }
    }

    /// (m37 r22) The team-mate throw's band table answers as `passing::ttm_distance` from every
    /// square of the pitch and of the boxes (and none) to every square of the pitch.
    #[test]
    fn the_team_mate_band_table_is_the_range_table() {
        let mut froms: Vec<Coord> = (0..SQUARES).map(Coord::from_index).collect();
        froms.extend([Coord::NONE, Coord::new(crate::geom::RSV_HOME_X, 3), Coord::new(crate::geom::RSV_AWAY_X, 9)]);
        for from in froms {
            for i in 0..SQUARES {
                let to = Coord::from_index(i);
                assert_eq!(ttm_band(from, to), crate::passing::ttm_distance(from, to).map_or(TTM_OUT, |d| d as u8), "{from:?} {to:?}");
            }
        }
    }

    /// No allocation outside the tests: the sources of the module name no heap type.
    #[test]
    fn the_lists_do_not_allocate() {
        for (name, text) in [
            ("legal.rs", include_str!("legal.rs")),
            ("legal/routes.rs", include_str!("legal/routes.rs")),
            ("legal/selfplay.rs", include_str!("legal/selfplay.rs")),
        ] {
            let body = text.split("#[cfg(test)]").next().unwrap();
            for (i, line) in body.lines().enumerate() {
                let code = line.split("//").next().unwrap();
                for bad in ["String", "Vec", "Box", "HashMap", "BTreeMap", "format!", "to_string", "collect"] {
                    assert!(!code.contains(bad), "{name}:{}: {bad} in {line}", i + 1);
                }
            }
        }
    }

    /// The list at a fresh selection of a blank-ish position: END_TURN and the declarations
    /// the step takes, every code sound.
    #[test]
    fn a_selection_lists_its_declarations_and_end_turn() {
        use crate::dice::SeededDice;
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::stack::{Entry, Stack};
        let mut pos = Position::blank();
        pos.board.set_coord(0, Coord::new(10, 7));
        pos.board.set_state(0, PState(STANDING | BIT_ACTIVE));
        pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.acting.slot = NO_SLOT;
        let ctx = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        let m: Machine<Action> = Machine::at_decision(Stack::new(), Entry::new(StepId::InitSelecting));
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        let st = legal(&m, &ctx, &mut buf, &mut s);
        assert!(matches!(st, Status::Listed | Status::Unsupported(_)), "{st:?}");
        for &c in buf.as_slice() {
            assert_eq!(trial(&m, &ctx, decode(c, &buf), &mut s), Trial::Accepted);
        }
    }

    use crate::dice::SeededDice;
    use crate::stack::{Entry, Stack};

    /// A home player at (10, 7) and an away player at (14, 7), both standing and active, MA 6;
    /// home plays.
    fn two_players() -> Position {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let mut pos = Position::blank();
        for (slot, x) in [(0u8, 10i8), (32, 14)] {
            pos.board.set_coord(slot, Coord::new(x, 7));
            pos.board.set_state(slot, PState(STANDING | BIT_ACTIVE));
            pos.players[slot as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        }
        pos.g.home_playing = true;
        pos.acting.slot = NO_SLOT;
        pos
    }

    /// The list at `m`: listed, every code accepted by a trial, and (unless `direct_only`) the
    /// same set as the trial oracle's.
    fn checked(m: &Machine<Action>, ctx: &Ctx<SeededDice>, direct_only: bool) -> Vec<Action> {
        on_big_stack(|| checked_here(m, ctx, direct_only))
    }

    /// (12-30) Runs `f` on a thread with a 64 MB stack: a debug build's trials of a whole list
    /// (a recursive machine copy per trial) need more than the 2 MB test thread, so a test run
    /// alone overflowed (a_kick_off_lists_every_square and others).
    fn on_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
        std::thread::scope(|s| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, f).unwrap().join().unwrap())
    }

    fn checked_here(m: &Machine<Action>, ctx: &Ctx<SeededDice>, direct_only: bool) -> Vec<Action> {
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        let st = legal(m, ctx, &mut buf, &mut s);
        assert_eq!(st, Status::Listed);
        let mut out = Vec::new();
        for &c in buf.as_slice() {
            let a = decode(c, &buf);
            assert_eq!(trial(m, ctx, a, &mut s), Trial::Accepted, "{a:?}");
            out.push(a);
        }
        if !direct_only {
            let mut ob = Box::new(LegalBuf::new());
            s.oracle = true;
            assert_eq!(legal(m, ctx, &mut ob, &mut s), Status::Listed);
            let mut d: Vec<Code> = buf.as_slice().to_vec();
            let mut o: Vec<Code> = ob.as_slice().to_vec();
            d.sort_unstable();
            o.sort_unstable();
            assert_eq!(d, o, "direct and trial lists differ");
        }
        out
    }

    /// The list at `m`, decoded, without trials (for machines built bare, whose apply may run
    /// past the step into sequences a bare stack does not hold).
    fn listed(m: &Machine<Action>, ctx: &Ctx<SeededDice>) -> Vec<Action> {
        on_big_stack(|| {
            let mut buf = Box::new(LegalBuf::new());
            let mut s = Box::new(Scratch::new());
            assert_eq!(legal(m, ctx, &mut buf, &mut s), Status::Listed);
            buf.as_slice().iter().map(|&c| decode(c, &buf)).collect()
        })
    }

    /// The trial oracle's list at `m`.
    fn oracle_list(m: &Machine<Action>, ctx: &Ctx<SeededDice>) -> Vec<Action> {
        on_big_stack(|| {
            let mut buf = Box::new(LegalBuf::new());
            let mut s = Box::new(Scratch::new());
            s.oracle = true;
            assert_eq!(legal(m, ctx, &mut buf, &mut s), Status::Listed);
            buf.as_slice().iter().map(|&c| decode(c, &buf)).collect()
        })
    }

    /// A player holding a Wisdom of the White Dwarf enhancement while nobody acts: a MOVE given
    /// up at once takes it away (`cleanup_granted_skills_on_deselect`), so it is listed; without
    /// the enhancement it changes nothing and is not (round 5, star slice).
    #[test]
    fn a_wisdom_holder_lists_the_declarations_that_take_it_away() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::WisdomOfTheWhiteDwarf);
        pos.board.set_coord(1, Coord::new(3, 3));
        pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
        let move_0 = Action::new(act::ACTIVATE, 0, PlayerAction::Pass as i16);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        // (Direct only: on a bare stack a declaration given up at once ends the machine's
        // sequence, so the oracle takes every declaration there.)
        assert!(!checked(&m, &ctx, true).contains(&move_0));
        pos.players = pos.players.with_own_grants();
        assert!(pos.players.grant_wisdom(0, 1));
        let (m, ctx) = at(StepId::InitSelecting, pos);
        let list = checked(&m, &ctx, true);
        assert!(list.contains(&move_0));
        // The bare keg does not deselect him: it changes nothing and is not listed.
        assert!(!list.contains(&Action::new(act::ACTIVATE, 0, PlayerAction::ThrowKeg as i16)));
    }

    /// The dialog rule (m37 r7, forced2 oracle: 64 decisions, a carrier with Strong Passing Game
    /// and no Hail Mary Pass): the Hail Mary pass, bare or with its receiver, is listed for a
    /// carrier who can pass to any square, not in a blizzard; a carrier whose skill adds strength
    /// to the pass is tried (StepHailMaryPass refuses him) and not listed.
    #[test]
    fn the_hail_mary_pass_is_listed_for_a_carrier_with_the_skill_only() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let hmp = |c: &Action| matches!(c.kind, act::ACTIVATE | act::ACTIVATE_WITH_TARGET) && (c.b & 0xff) == PlayerAction::HailMaryPass as i16;
        let with = |extra: &[SkillId], weather: crate::enums::Weather| {
            let mut pos = two_players();
            pos.board.set_coord(1, Coord::new(8, 3));
            pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
            pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
            let mut skills = SkillSet([0; 4]);
            for &s in extra {
                skills.insert(s);
            }
            pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 3, 9], skills, PropSet::EMPTY);
            pos.g.ball = Coord::new(10, 7);
            pos.g.ball_in_play = true;
            pos.g.weather = weather;
            let (m, ctx) = at(StepId::InitSelecting, pos);
            (listed(&m, &ctx).iter().filter(|c| hmp(c)).count(), client_never_sends(&ctx.pos, &Action::new(act::ACTIVATE_WITH_TARGET, 0, PlayerAction::HailMaryPass as i16 | 1 << 8)))
        };
        use crate::enums::Weather;
        let (n, off) = with(&[], Weather::Nice);
        assert_eq!((n, off), (0, true));
        let (n, off) = with(&[SkillId::HailMaryPass], Weather::Nice);
        assert!(n >= 1 && !off, "{n} {off}");
        assert_eq!(with(&[SkillId::HailMaryPass], Weather::Blizzard), (0, true));
        // With Strong Passing Game the receiver form is tried: on a bare stack the trial
        // decides, and StepHailMaryPass is never reached without a pass square.
        let (n_spg, _) = with(&[SkillId::HailMaryPass, SkillId::StrongPassingGame], Weather::Nice);
        assert!(n_spg <= n, "{n_spg} {n}");
    }

    /// StepMoveDodge, the dialog rule: a failed dodge away from two opposing Arm Bar players.
    /// With a team re-roll open the wait is the re-roll dialog (or, after a decline, the Arm
    /// Bar choice the payload cannot tell from it): the re-roll answers, the two Arm Bar
    /// players and nobody (the choice's answers), never anybody else. With no re-roll open the
    /// wait is the Arm Bar choice alone: the two players and nobody, no re-roll answer. One
    /// Arm Bar player: no choice, the re-roll answers only.
    #[test]
    fn a_failed_dodge_lists_the_dialogs_answers_only() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::move_dodge;
        let base = |arm_bars: &[(u8, Coord)], re_roll: bool| {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.board.set_coord(3, Coord::new(6, 5));
            pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
            pos.players[3] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
            pos.acting.slot = 3;
            pos.acting.action = Some(PlayerAction::Move);
            pos.acting.set_flag(crate::state::ap::DODGING, true);
            if re_roll {
                pos.turn[0].rerolls = 1;
            } else {
                pos.active_turn().set_flag(crate::state::td::REROLL_USED, true);
            }
            // A player of the other team next to the square left without Arm Bar.
            pos.board.set_coord(45, Coord::new(5, 6));
            pos.board.set_state(45, PState(STANDING | BIT_ACTIVE));
            for &(slot, at) in arm_bars {
                let mut skills = SkillSet([0; 4]);
                skills.insert(SkillId::ArmBar);
                pos.board.set_coord(slot, at);
                pos.board.set_state(slot, PState(STANDING | BIT_ACTIVE));
                pos.players[slot as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
            }
            let mut e = Entry::new(StepId::MoveDodge);
            for (key, v) in [
                (crate::enums::ParamKey::GotoLabelOnFailure, crate::enums::Label::STEADY_FOOTING as i32),
                (crate::enums::ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32),
                (crate::enums::ParamKey::CoordinateTo, Coord::new(6, 5).pack() as i32),
            ] {
                move_dodge::set_param(&mut e, &crate::machine::Param { key, v });
            }
            // A seed whose dodge fails: the step waits.
            (1..400u64)
                .find_map(|seed| {
                    let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                    let mut e2 = e;
                    let mut fx = Box::new(Fx::new());
                    (move_dodge::start(&mut c, &mut e2, &mut fx) == crate::machine::Flow::Continue).then(|| (Machine::at_decision(Stack::new(), e2), c))
                })
                .expect("a failed dodge that waits")
        };
        let two = [(40u8, Coord::new(4, 5)), (41, Coord::new(4, 4))];
        let kinds = |l: &[Action], k: u8| l.iter().filter(|a| a.kind == k).count();
        let sel = |l: &[Action], s: i16| l.contains(&Action::new(act::SELECT_PLAYER, s, 0));
        // The re-roll offer: its answers only (the decline leads to the Arm Bar wait).
        let (m, ctx) = base(&two, true);
        assert!(!prompt::arm_bar_wait(&ctx.pos, m.current().unwrap()));
        let l = listed(&m, &ctx);
        assert!(l.contains(&Action::new(act::USE_RE_ROLL, 0, 0)) && l.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)), "{l:?}");
        assert_eq!(kinds(&l, act::SELECT_PLAYER) + kinds(&l, act::SELECT_NONE), 0, "{l:?}");
        // The Arm Bar choice alone (no re-roll left: `ARM_BAR_WAIT` set).
        let (m, ctx) = base(&two, false);
        assert!(prompt::arm_bar_wait(&ctx.pos, m.current().unwrap()));
        let l = listed(&m, &ctx);
        assert!(sel(&l, 40) && sel(&l, 41) && l.contains(&Action::new(act::SELECT_NONE, 0, 0)), "{l:?}");
        assert_eq!(kinds(&l, act::SELECT_PLAYER), 2, "{l:?}");
        assert_eq!(kinds(&l, act::DECLINE_RE_ROLL) + kinds(&l, act::USE_RE_ROLL), 0, "{l:?}");
        // One Arm Bar player: the re-roll dialog only.
        let (m, ctx) = base(&two[..1], true);
        let l = listed(&m, &ctx);
        assert!(l.iter().all(|a| matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL)) && !l.is_empty(), "{l:?}");
    }

    /// StepPushback, the dialog rule: with the defender's Stand Firm question open the list is
    /// the skill answers only (a PUSH_TO there would skip the question); once declined, the
    /// push squares (and no skill answer).
    #[test]
    fn a_push_with_the_stand_firm_question_open_lists_the_answers_only() {
        use crate::geom::Dir;
        use crate::machine::{Fx, Param};
        use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
        use crate::steps::pushback;
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 40;
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(40, Coord::new(6, 5));
        pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::StandFirm);
        pos.players[40].set_skills(skills);
        let mut e = Entry::new(StepId::Pushback);
        let square = pushback::square_word(Coord::new(6, 5), Dir::East, true, false, false);
        pushback::set_param(&mut e, &Param { key: crate::enums::ParamKey::StartingPushbackSquare, v: square as i32 });
        pushback::set_param(&mut e, &Param { key: crate::enums::ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let mut ctx = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        assert_eq!(pushback::start(&mut ctx, &mut e, &mut Box::new(Fx::new())), crate::machine::Flow::Continue);
        let m = Machine::at_decision(Stack::new(), e);
        let l = listed(&m, &ctx);
        assert!(!l.is_empty() && l.iter().all(|a| a.kind == act::USE_SKILL), "{l:?}");
        assert!(l.contains(&Action::new(act::USE_SKILL, 0, SkillId::StandFirm as i16)), "{l:?}");
        // Declined: the squares.
        let mut e2 = e;
        let flow = pushback::command(&mut ctx, &mut e2, &Action::new(act::USE_SKILL, 0, SkillId::StandFirm as i16), &mut Box::new(Fx::new()));
        assert_eq!(flow, crate::machine::Flow::Continue);
        let l = listed(&Machine::at_decision(Stack::new(), e2), &ctx);
        assert!(l.contains(&Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0)), "{l:?}");
        assert!(l.iter().all(|a| a.kind == act::PUSH_TO), "{l:?}");
    }

    /// StepPushback with StepFollowup below (m37): the free squares by class
    /// (`Lister::push_square`) list what one trial a square lists, with one trial a class.
    #[test]
    fn the_free_push_squares_by_class_list_what_their_trials_list() {
        use crate::geom::Dir;
        use crate::machine::{Fx, Param};
        use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
        use crate::steps::pushback;
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 40;
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(40, Coord::new(6, 5));
        pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(41, Coord::new(7, 6));
        pos.board.set_state(41, PState(STANDING | BIT_ACTIVE));
        let mut e = Entry::new(StepId::Pushback);
        let square = pushback::square_word(Coord::new(6, 5), Dir::East, true, false, false);
        pushback::set_param(&mut e, &Param { key: crate::enums::ParamKey::StartingPushbackSquare, v: square as i32 });
        pushback::set_param(&mut e, &Param { key: crate::enums::ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let mut ctx = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        assert_eq!(pushback::start(&mut ctx, &mut e, &mut Box::new(Fx::new())), crate::machine::Flow::Continue);
        let mut below = Stack::new();
        assert!(below.push(Entry::new(StepId::Followup)));
        let m = Machine::at_decision(below, e);
        let l = listed(&m, &ctx);
        assert_eq!(l, oracle_list(&m, &ctx));
        assert!(l.contains(&Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0)), "{l:?}");
        // Every free square within three of the attacker: the 48 squares around him less the
        // defender's and the occupied one.
        assert_eq!(l.iter().filter(|a| a.kind == act::PUSH_TO).count(), 48 - 2, "{l:?}");
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        let _ = legal(&m, &ctx, &mut buf, &mut s);
        assert!(buf.trials < 10, "{} trials", buf.trials);
    }

    /// StepSelectBlitzTarget, the dialog rule: the target names the acting player or an
    /// opponent who can be blocked; never a team-mate or a fallen opponent.
    #[test]
    fn a_blitz_target_names_the_blitzer_or_a_standing_opponent() {
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Blitz);
        for (slot, x, st) in [(2u8, 9i8, STANDING), (40, 12, STANDING), (41, 14, PRONE)] {
            pos.board.set_coord(slot, Coord::new(x, 7));
            pos.board.set_state(slot, PState(st | BIT_ACTIVE));
        }
        let (m, ctx) = at(StepId::SelectBlitzTarget, pos);
        let targets = blitz_targets(&ctx.pos);
        assert!(targets & 1 << 0 != 0 && targets & 1 << 40 != 0);
        assert!(targets & 1 << 2 == 0 && targets & 1 << 41 == 0);
        for direct in [true, false] {
            let l = if direct { listed(&m, &ctx) } else { oracle_list(&m, &ctx) };
            for a in l.iter().filter(|a| a.kind == act::SELECT_PLAYER) {
                assert!(targets & 1 << a.a != 0, "{a:?} (direct {direct})");
            }
        }
    }

    /// A standing, active player at `c` with `skill`.
    fn place_with(pos: &mut Position, slot: u8, c: Coord, skill: Option<SkillId>) {
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        pos.board.set_coord(slot, c);
        pos.board.set_state(slot, PState(STANDING | BIT_ACTIVE));
        pos.players[slot as usize].stats[crate::state::stat::MA] = 6;
        pos.players[slot as usize].stats[crate::state::stat::ST] = 3;
        let mut skills = SkillSet([0; 4]);
        if let Some(s) = skill {
            skills.insert(s);
        }
        pos.players[slot as usize].set_skills(skills);
    }

    /// The mover (slot 3) stepped from (5,5) to (6,5); next to (5,5): 40 with `skill`, 41
    /// without it; 42 with `skill` far away.
    fn left_square(skill: SkillId) -> Position {
        use crate::pstate::{PState, BIT_ACTIVE, MOVING};
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        place_with(&mut pos, 3, Coord::new(6, 5), None);
        pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        pos.acting.slot = 3;
        pos.acting.action = Some(PlayerAction::Move);
        place_with(&mut pos, 40, Coord::new(4, 5), Some(skill));
        place_with(&mut pos, 41, Coord::new(5, 4), None);
        place_with(&mut pos, 42, Coord::new(12, 10), Some(skill));
        pos
    }

    /// StepShadowing and StepTentacles, the dialog rule: the player choice names nobody or a
    /// player the engine's PlayerChoice offers (next to the square left, with the skill),
    /// never another opponent (the step would take him).
    #[test]
    fn the_shadowing_and_tentacles_choices_name_the_offered_players_only() {
        use crate::machine::Param;
        use crate::steps::{shadowing, tentacles, NO_PLAYER};
        for (step, skill) in [(StepId::Shadowing, SkillId::Shadowing), (StepId::Tentacles, SkillId::Tentacles)] {
            let pos = left_square(skill);
            let mut e = Entry::new(step);
            let from = Param { key: crate::enums::ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 };
            if step == StepId::Shadowing {
                shadowing::set_param(&mut e, &from);
            } else {
                tentacles::set_param(&mut e, &from);
            }
            // The offered players: 40 only (41 lacks the skill, 42 is not next to the square).
            let offered = |s: u8| {
                if step == StepId::Shadowing {
                    shadowing::is_shadower(&pos, 3, s)
                } else {
                    tentacles::is_holder(&pos, 3, s)
                }
            };
            assert!(offered(40) && !offered(41), "{step:?}");
            let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
            let m = Machine::at_decision(Stack::new(), e);
            for direct in [true, false] {
                let l = if direct { listed(&m, &ctx) } else { oracle_list(&m, &ctx) };
                let b = (step == StepId::Tentacles) as i16;
                assert!(l.contains(&Action::new(act::SHADOW_CHOICE, NO_PLAYER, b)), "{step:?} {l:?}");
                // (40 is listed when his answer plays on this bare position; the dice and the
                // move squares decide that, not the filter.)
                assert!(l.iter().all(|a| a.kind == act::SHADOW_CHOICE && (a.a == NO_PLAYER || a.a == 40)), "{step:?} {l:?}");
            }
        }
    }

    /// StepDivingTackle, the dialog rule: nobody or an eligible diving tackler.
    #[test]
    fn the_diving_tackle_choice_names_an_eligible_tackler_only() {
        use crate::enums::{Label, ParamKey};
        use crate::machine::Param;
        use crate::steps::diving_tackle;
        let pos = left_square(SkillId::DivingTackle);
        assert_eq!(crate::moves::eligible_diving_tacklers(&pos, Coord::new(5, 5), Coord::new(6, 5)), 1 << 40);
        let mut e = Entry::new(StepId::DivingTackle);
        for (key, v) in [
            (ParamKey::GotoLabelOnSuccess, Label::RETRY_DODGE as i32),
            (ParamKey::CoordinateFrom, Coord::new(5, 5).pack() as i32),
            (ParamKey::CoordinateTo, Coord::new(6, 5).pack() as i32),
            (ParamKey::DodgeRoll, 3),
        ] {
            diving_tackle::set_param(&mut e, &Param { key, v });
        }
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.contains(&Action::new(act::SELECT_NONE, 0, 0)), "{l:?}");
        assert!(l.contains(&Action::new(act::SELECT_PLAYER, 40, 0)), "{l:?}");
        assert!(l.iter().all(|a| a.kind == act::SELECT_NONE || a == &Action::new(act::SELECT_PLAYER, 40, 0)), "{l:?}");
    }

    /// StepAnimalSavagery, the dialog rule: while the step holds a target list its targets
    /// only; at its other waits no target.
    #[test]
    fn the_savagery_target_is_one_of_the_step_targets() {
        use crate::steps::animal_savagery::{choice_targets, ATTACK_SHIFT, END_TURN, IDS_SHIFT};
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.options |= crate::state::opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        place_with(&mut pos, 1, Coord::new(5, 5), Some(SkillId::AnimalSavagery));
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Block);
        place_with(&mut pos, 2, Coord::new(5, 6), None);
        place_with(&mut pos, 4, Coord::new(6, 6), None);
        place_with(&mut pos, 5, Coord::new(12, 12), None);
        place_with(&mut pos, 40, Coord::new(4, 5), None);
        let mut e = Entry::new(StepId::AnimalSavagery);
        e.p[END_TURN] = 2 << IDS_SHIFT | 1 << ATTACK_SHIFT;
        assert_eq!(choice_targets(&pos, &e), Some(1 << 2 | 1 << 4));
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind == act::SAVAGERY_TARGET && (a.a == 2 || a.a == 4)), "{l:?}");
        // No target list (the re-roll offer, the Primal Savagery question): no target.
        let e = Entry::new(StepId::AnimalSavagery);
        assert_eq!(choice_targets(&ctx.pos, &e), None);
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind != act::SAVAGERY_TARGET), "{l:?}");
    }

    /// StepBribes, the dialog rule: the argue question while the argue is unanswered, else the
    /// bribe question; each names nobody or the fouler.
    #[test]
    fn the_argue_and_bribe_questions_are_told_apart() {
        use crate::steps::bribes;
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.options |= crate::state::opt::ARGUE_THE_CALL;
        place_with(&mut pos, 1, Coord::new(5, 5), None);
        place_with(&mut pos, 2, Coord::new(8, 5), None);
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Foul);
        pos.turn[0].bribes = 1;
        pos.turn[0].bribes_used = 0;
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let e = Entry::new(StepId::Bribes);
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind == act::ARGUE_THE_CALL && (a.a == 0 || a.a == 2)), "{l:?}");
        let mut e = Entry::new(StepId::Bribes);
        let mut s = bribes::state_of(&e);
        s.argue_choice = Some(false);
        bribes::store(&mut e, &s);
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind == act::USE_BRIBE && (a.a == 0 || a.a == 2)), "{l:?}");
    }

    /// StepTouchback, the dialog rule: the receiving team's standing players on the pitch.
    #[test]
    fn a_touchback_names_a_receiving_player_with_tackle_zones() {
        use crate::pstate::{PState, PRONE};
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        // The away team receives: 40 stands, 41 is prone; home 2 stands.
        place_with(&mut pos, 40, Coord::new(20, 5), None);
        place_with(&mut pos, 41, Coord::new(20, 7), None);
        pos.board.set_state(41, PState(PRONE));
        place_with(&mut pos, 2, Coord::new(5, 5), None);
        let (m, ctx) = at(StepId::Touchback, pos);
        let l = listed(&m, &ctx);
        assert!(l.iter().all(|a| a.kind != act::TOUCHBACK || a.a == 40), "{l:?}");
    }

    /// The dialog rule at the steps whose waits share a list: StepPlaceBall's phase, the
    /// Trickster's three dialogs, StepPickUp's re-roll offer.
    #[test]
    fn steps_with_several_dialogs_list_the_open_dialogs_answers() {
        use crate::reroll::{action, set_action};
        use crate::steps::{pick_up, place_ball, trickster};
        let pos = two_players();
        // PlaceBall: the skill question (ASK) lists no square; the square choice no skill.
        let mut e = Entry::new(StepId::PlaceBall);
        e.p[place_ball::PHASE] = place_ball::ASK;
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind != act::PLACE_BALL_SQUARE), "{l:?}");
        e.p[place_ball::PHASE] = place_ball::SELECT;
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind != act::USE_SKILL), "{l:?}");
        // Trickster: the skill question lists no square and no pick-up choice.
        let e = Entry::new(StepId::Trickster);
        assert_eq!(trickster::wait(&e), trickster::WAIT_SKILL);
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind != act::TRICKSTER_MOVE && a.kind != act::PICK_UP_CHOICE), "{l:?}");
        // PickUp: the re-roll offer lists no pick-up choice.
        let mut e = Entry::new(StepId::PickUp);
        e.p[pick_up::STATE] = 1 << 4;
        set_action(&mut e.p[pick_up::STATE], pick_up::RR_SHIFT, action::PICK_UP);
        assert!(pick_up::re_roll_wait(&e));
        let l = listed(&Machine::at_decision(Stack::new(), e), &ctx);
        assert!(l.iter().all(|a| a.kind != act::PICK_UP_CHOICE), "{l:?}");
    }

    /// StepFollowup, the dialog rule: with the defender's Fend question open the skill
    /// answers, no follow-up answer; without it no skill answer.
    #[test]
    fn the_follow_up_lists_the_fend_question_or_the_follow_up() {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        place_with(&mut pos, 1, Coord::new(5, 5), None);
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Block);
        place_with(&mut pos, 40, Coord::new(7, 5), Some(SkillId::Fend));
        pos.g.defender = 40;
        // (m37) InitBlocking published the old defender state (a Followup never runs without).
        let mut e = Entry::new(StepId::Followup);
        e.p[crate::steps::followup::OLD_DEFENDER_STATE] =
            pos.board.state(40).and_then(|s| crate::pstate::PState::to_word(s.0 as i32)).unwrap_or(0);
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        assert!(prompt::followup_question(&ctx.pos, m.current().unwrap()));
        let l = listed(&m, &ctx);
        assert!(l.iter().all(|a| a.kind != act::FOLLOWUP), "{l:?}");
        let mut pos = ctx.pos;
        pos.players[40].set_skills(SkillSet([0; 4]));
        let (m, ctx) = at(StepId::Followup, pos);
        assert!(!prompt::followup_question(&ctx.pos, m.current().unwrap()));
        let l = listed(&m, &ctx);
        assert!(l.iter().all(|a| a.kind != act::USE_SKILL), "{l:?}");
    }

    /// StepGoForIt, the dialog rule: a failed rush with a team re-roll lists the re-roll
    /// answers only (no end, no player, no skill answer of a skill the dialog does not list).
    #[test]
    fn a_failed_rush_lists_the_re_roll_answers_only() {
        use crate::machine::{Fx, Param};
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::go_for_it;
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.turn[0].rerolls = 2;
        pos.board.set_coord(3, Coord::new(5, 5));
        pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        pos.players[3].stats[crate::state::stat::MA] = 6;
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Block);
        pos.players[3].set_skills(skills);
        pos.board.set_coord(40, Coord::new(9, 9));
        pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = 3;
        pos.acting.action = Some(PlayerAction::Move);
        pos.acting.set_flag(crate::state::ap::GOES_FOR_IT, true);
        pos.acting.current_move = 7;
        let mut e = Entry::new(StepId::GoForIt);
        go_for_it::set_param(&mut e, &Param { key: crate::enums::ParamKey::GotoLabelOnFailure, v: crate::enums::Label::STEADY_FOOTING as i32 });
        let (m, ctx) = (1..400u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = e;
                (go_for_it::start(&mut c, &mut e2, &mut Box::new(Fx::new())) == crate::machine::Flow::Continue).then(|| (Machine::at_decision(Stack::new(), e2), c))
            })
            .expect("a failed rush that waits");
        let l = listed(&m, &ctx);
        assert!(l.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)) && l.contains(&Action::new(act::USE_RE_ROLL, 0, 0)), "{l:?}");
        assert!(l.iter().all(|a| matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL)), "{l:?}");
        assert_eq!(oracle_list(&m, &ctx).len(), l.len());
    }

    /// Savage Blow at StepBlockRoll: every non-empty set of the three dice, indexes increasing
    /// (`block_roll::pack_indexes`), seven codes, each taken by the step (round 5, star slice).
    #[test]
    fn a_savage_blow_lists_every_set_of_the_dice() {
        use crate::steps::block_roll::{pack_indexes, BLOCK_ROLL, NR_OF_DICE};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 32;
        pos.board.set_coord(32, Coord::new(11, 7));
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::SavageBlow);
        pos.players[0].set_skills(skills);
        let e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 3).with(BLOCK_ROLL, crate::steps::pack_dice(&[1, 2, 3]));
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let multi: Vec<Action> = listed(&m, &ctx).into_iter().filter(|a| a.kind == act::USE_MULTI_BLOCK_DICE).collect();
        let mut want = Vec::new();
        for set in [&[0usize][..], &[1], &[0, 1], &[2], &[0, 2], &[1, 2], &[0, 1, 2]] {
            let (n, b) = pack_indexes(set).unwrap();
            want.push(Action::new(act::USE_MULTI_BLOCK_DICE, n, b));
        }
        assert_eq!(multi, want);
        let mut s = Box::new(Scratch::new());
        for a in multi {
            assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{a:?}");
        }
    }

    /// (12-30, accepted_codes) StepHitAndRun: the decline is CLIENT_END_TURN
    /// (HitAndRunLogicModule :46-49), listed and accepted besides the squares; SELECT_NONE (a
    /// command the step does not read) is not.
    #[test]
    fn hit_and_run_lists_the_decline() {
        big_stack(hit_and_run_case);
    }

    fn hit_and_run_case() {
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::HitAndRun);
        pos.players[0].set_skills(skills);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        let mut ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::HitAndRun);
        assert_eq!(crate::steps::hit_and_run::start(&mut ctx, &mut e, &mut Box::new(Fx::new())), crate::machine::Flow::Continue);
        let m = Machine::at_decision(Stack::new(), e);
        let list = checked(&m, &ctx, false);
        assert!(list.contains(&Action::new(act::END_TURN, 0, 0)), "{list:?}");
        assert!(list.iter().any(|a| a.kind == act::HIT_AND_RUN), "{list:?}");
        assert!(!list.iter().any(|a| a.kind == act::SELECT_NONE), "{list:?}");
    }

    /// (12-30, accepted_codes) StepInitPunt at the square wait: the client's PUNT state is a
    /// MoveLogicModule, so the ends are listed (StepInitPunt :76-91 takes both); at the
    /// punt-to-crowd question (a dialog) they are not.
    #[test]
    fn init_punt_lists_the_ends_at_the_square_wait() {
        big_stack(init_punt_case);
    }

    fn init_punt_case() {
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Punt);
        pos.players[0].set_skills(skills);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Punt);
        for (x, ends) in [(10, true), (0, false)] {
            let mut pos = pos;
            pos.board.set_coord(0, Coord::new(x, 7));
            let mut ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
            let mut e = Entry::new(StepId::InitPunt);
            assert_eq!(crate::steps::punt_steps::init_punt::start(&mut ctx, &mut e, &mut Box::new(Fx::new())), crate::machine::Flow::Continue);
            let m = Machine::at_decision(Stack::new(), e);
            let list = checked(&m, &ctx, false);
            for k in [act::END_TURN, act::END_PLAYER_ACTION] {
                assert_eq!(list.contains(&Action::new(k, 0, 0)), ends, "x {x}: {list:?}");
            }
        }
    }

    /// (12-30, accepted_codes) The second pass of a blitz that has neither moved nor blocked:
    /// committed, the end of the action (the deselect and the confirmation, listed as one
    /// ACKNOWLEDGE) is listed and accepted, and the deselect alone (END_PLAYER_ACTION, which
    /// only opens the dialog) is not; uncommitted, the deselect ends it and no confirm is listed.
    #[test]
    fn a_committed_blitz_lists_the_confirmed_end() {
        big_stack(committed_blitz_case);
    }

    /// (A debug build's trials of a whole selection list need more than the test thread's
    /// stack.)
    fn big_stack(f: fn()) {
        std::thread::Builder::new().stack_size(64 << 20).spawn(f).unwrap().join().unwrap();
    }

    fn committed_blitz_case() {
        use crate::state::{ts, TargetSel};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        for committed in [false, true] {
            pos.target = Some(TargetSel { status: ts::SELECTED, selected: 32, committed, ..TargetSel::NEW });
            let (m, ctx) = at(StepId::InitSelecting, pos);
            let list = checked(&m, &ctx, true);
            assert_eq!(list.contains(&Action::new(act::ACKNOWLEDGE, 0, 0)), committed, "committed {committed}: {list:?}");
            assert_eq!(list.contains(&Action::new(act::END_PLAYER_ACTION, 0, 0)), !committed, "committed {committed}: {list:?}");
        }
    }

    /// (12-30, accepted_codes) A blitzer waiting at StepInitMoving: the client's BLITZ state
    /// sends BLITZ_MOVE and the block of the selected target (BlitzLogicModule :77,
    /// BlockLogicExtension :202-208); both listed and accepted, direct and oracle alike.
    #[test]
    fn a_blitzer_at_init_moving_lists_the_blitz_move_and_the_block() {
        big_stack(blitzer_at_init_moving_case);
    }

    fn blitzer_at_init_moving_case() {
        use crate::state::{ts, TargetSel};
        let mut pos = two_players();
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        pos.target = Some(TargetSel { status: ts::SELECTED, selected: 32, committed: true, ..TargetSel::NEW });
        let (m, ctx) = at(StepId::InitMoving, pos);
        let list = checked(&m, &ctx, false);
        assert!(list.contains(&Action::new(act::BLOCK, 32, 0)), "{list:?}");
        assert!(list.iter().any(|a| a.kind == act::BLITZ_MOVE), "{list:?}");
        // (c13d) One route table: every route decodes to a path, and each blitz move's path is a
        // move's path (the MOVE codes were not left decoding against a rebuilt table).
        let paths = |k: u8| list.iter().filter(move |a| a.kind == k).map(|a| a.path).collect::<Vec<_>>();
        let (moves, blitz) = (paths(act::MOVE), paths(act::BLITZ_MOVE));
        assert!(moves.iter().chain(&blitz).all(|p| !p.is_empty()));
        assert!(blitz.iter().all(|p| moves.contains(p)), "{blitz:?}");
    }

    /// (12-30) CLIENT_USE_HATRED at StepBlockRoll: listed (it was never) when the dialog offers
    /// it (a Hatred holder, a Skull, a hated defender), accepted; not for a player without the
    /// skill (client_never_sends); the list equals the trial oracle's.
    #[test]
    fn a_block_roll_lists_the_hatred_re_roll() {
        // (A debug build's trials of the whole BlockRoll list need more than the test thread's
        // stack.)
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                hatred_case(false);
                hatred_case(true);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    fn hatred_case(hatred: bool) {
        use crate::steps::block_roll::{BLOCK_ROLL, NR_OF_DICE};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 32;
        pos.board.set_coord(32, Coord::new(11, 7));
        let mut skills = SkillSet([0; 4]);
        if hatred {
            skills.insert(SkillId::Hatred);
        }
        pos.players[0].set_skills(skills);
        pos.players[0].hatred = 1 << 11;
        pos.players[32].keywords = 1 << 11;
        // A Skull (die 1) and a Push.
        let e = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, crate::steps::pack_dice(&[1, 3]));
        assert_eq!(crate::steps::block_roll::hatred_offered(&pos, &e), Some(hatred));
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let list = checked(&m, &ctx, false);
        assert_eq!(list.contains(&Action::new(act::USE_HATRED, 0, 0)), hatred, "hatred {hatred}: {list:?}");
    }

    /// StepRightStuff's team re-roll offer for a failed landing: the thrown player, whom
    /// `about` does not name, gets his own skills' USE_RE_ROLL codes listed (the step takes
    /// any USE_RE_ROLL as the team re-roll; round 5, star slice).
    #[test]
    fn a_failed_landing_lists_the_thrown_players_re_roll_skills() {
        use crate::enums::ParamKey;
        use crate::machine::Param;
        use crate::pstate::{PState, BIT_ACTIVE, IN_THE_AIR, MOVING, STANDING};
        use crate::steps::right_stuff;
        let mut pos = two_players();
        pos.board.set_coord(0, Coord::new(4, 6));
        pos.board.set_state(0, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(1, Coord::new(6, 6));
        pos.board.set_state(1, PState(IN_THE_AIR | BIT_ACTIVE));
        pos.acting.slot = 0;
        pos.g.thrower = 0;
        pos.turn[0].rerolls = 1;
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Dodge);
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 8], skills, crate::props::PropSet::EMPTY);
        let mut e = Entry::new(StepId::RightStuff);
        right_stuff::init_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: crate::enums::Label::END_THROW_TEAM_MATE as i32 });
        right_stuff::init_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 0 });
        for (key, v) in [
            (ParamKey::ThrownPlayerId, 1),
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::PassResultParam, 0),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
        ] {
            right_stuff::set_param(&mut e, &Param { key, v });
        }
        // A seed whose landing roll fails: the step waits on the team re-roll offer.
        let (e, ctx) = (1..200u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = e;
                let mut fx = Box::new(Fx::new());
                (right_stuff::start(&mut c, &mut e2, &mut fx) == crate::machine::Flow::Continue).then_some((e2, c))
            })
            .expect("a failed landing");
        let m = Machine::at_decision(Stack::new(), e);
        let code = Action::new(act::USE_RE_ROLL, crate::reroll::named::skill(SkillId::Dodge) as i16, 0);
        assert!(listed(&m, &ctx).contains(&code));
        let mut s = Box::new(Scratch::new());
        assert_eq!(trial(&m, &ctx, code, &mut s), Trial::Accepted);
    }

    /// StepRightStuff's re-roll dialog for a thrown player with Swoop (m34, the dialog rule):
    /// the dialog names Swoop as a re-roll source (USE_RE_ROLL of the skill, listed); USE_SKILL
    /// Swoop, which the step would take, is no answer of the dialog and is not listed.
    #[test]
    fn a_failed_landing_of_a_swooping_player_lists_his_swoop() {
        use crate::enums::ParamKey;
        use crate::machine::Param;
        use crate::pstate::{PState, BIT_ACTIVE, IN_THE_AIR, MOVING, STANDING};
        use crate::steps::right_stuff;
        let mut pos = two_players();
        pos.board.set_coord(0, Coord::new(4, 6));
        pos.board.set_state(0, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(1, Coord::new(6, 6));
        pos.board.set_state(1, PState(IN_THE_AIR | BIT_ACTIVE));
        pos.acting.slot = 0;
        pos.g.thrower = 0;
        pos.turn[0].rerolls = 1;
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Swoop);
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 8], skills, crate::props::PropSet::EMPTY);
        let mut e = Entry::new(StepId::RightStuff);
        right_stuff::init_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: crate::enums::Label::END_THROW_TEAM_MATE as i32 });
        right_stuff::init_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 0 });
        for (key, v) in [
            (ParamKey::ThrownPlayerId, 1),
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::PassResultParam, 0),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
        ] {
            right_stuff::set_param(&mut e, &Param { key, v });
        }
        let (e, ctx) = (1..200u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = e;
                let mut fx = Box::new(Fx::new());
                (right_stuff::start(&mut c, &mut e2, &mut fx) == crate::machine::Flow::Continue).then_some((e2, c))
            })
            .expect("a failed landing");
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &ctx);
        assert!(!list.contains(&Action::new(act::USE_SKILL, 1, SkillId::Swoop as i16)));
        assert!(list.iter().all(|a| a.kind != act::USE_SKILL));
        let code = Action::new(act::USE_RE_ROLL, crate::reroll::named::skill(SkillId::Swoop) as i16, 0);
        assert!(list.contains(&code));
    }

    /// StepTentacles waiting on the Tentacles player's re-roll offer (a failed roll in a
    /// pass-block window, his team holding a re-roll): the re-roll answers are listed, the
    /// Tentacles question's SHADOW_CHOICE is not (12-27, the reach lane's port).
    #[test]
    fn the_tentacles_re_roll_offer_lists_the_re_roll_answers() {
        use crate::enums::{Label, ParamKey};
        use crate::machine::{Flow, Param};
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::tentacles;
        let mut pos = Position::blank();
        pos.board.set_coord(3, Coord::new(6, 5));
        pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = 3;
        pos.acting.action = Some(PlayerAction::Move);
        pos.acting.set_flag(crate::state::ap::DODGING, true);
        pos.board.set_coord(40, Coord::new(5, 4));
        pos.board.set_state(40, PState(STANDING));
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Tentacles);
        pos.players[40].set_skills(skills);
        pos.players[40].stats[crate::state::stat::ST] = 3;
        pos.players[3].stats[crate::state::stat::ST] = 3;
        pos.g.defender = 41;
        pos.g.home_playing = true;
        pos.g.turn_mode = crate::enums::TurnMode::PassBlock;
        pos.turn[1].rerolls = 1;
        let mut e = Entry::new(StepId::Tentacles);
        tentacles::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::END_MOVING as i32 });
        tentacles::set_param(&mut e, &Param { key: ParamKey::CoordinateFrom, v: Coord::new(5, 5).pack() as i32 });
        let choose = Action::new(act::SHADOW_CHOICE, 40, 1);
        let (e, ctx) = (1..200u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = e;
                let mut fx = Box::new(Fx::new());
                (tentacles::command(&mut c, &mut e2, &choose, &mut fx) == Flow::Continue).then_some((e2, c))
            })
            .expect("a failed Tentacles roll");
        assert!(tentacles::offer_waiting(&e));
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &ctx);
        assert!(list.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)), "{list:?}");
        assert!(list.contains(&Action::new(act::USE_RE_ROLL, 0, 0)), "{list:?}");
        assert!(list.iter().all(|a| matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL)), "{list:?}");
        let mut s = Box::new(Scratch::new());
        for a in list {
            assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{a:?}");
        }
        // The Team Mascot on offer (no team re-roll left, the re-roll team's mascot): its named
        // answer is listed (an accept that names it rolls the mascot).
        let mut pos = ctx.pos;
        pos.turn[1].rerolls = 0;
        pos.turn[1].inducements |= crate::state::ind::MASCOT;
        let mut c = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        c.pos.g.named_re_roll = crate::reroll::named::NONE;
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &c);
        let mascot = Action::new(act::USE_RE_ROLL, crate::reroll::named::TEAM_MASCOT as i16, 0);
        assert!(list.contains(&mascot), "{list:?}");
        assert_eq!(trial(&m, &c, mascot, &mut s), Trial::Accepted);
    }

    /// StepApothecaryMultiple's keyword question of Getting Even (engine self-play options2
    /// goblin v undead seed 47048): the list holds KEYWORD_SELECTION of the named player for
    /// each keyword the dialog offers (the attacker's keywords he does not hate already) and
    /// nothing else; his coach answers; before the question the apothecaries dialog is listed.
    #[test]
    fn the_multi_block_keyword_question_lists_the_offered_keywords_of_the_named_player() {
        use crate::enums::{ApothecaryMode, ParamKey};
        use crate::injury::{kind, Injury};
        use crate::machine::{Flow, Param};
        use crate::pstate::{PState, BADLY_HURT, SERIOUS_INJURY, STANDING};
        use crate::steps::multi_block::apothecary_multiple as am;
        const ATT: Slot = 0;
        const D1: Slot = 32;
        const D2: Slot = 33;
        let (human, undead, orc) = (17u8, 40u8, 30u8);
        let mut pos = Position::blank();
        for (s, x) in [(ATT, 10i8), (D1, 11), (D2, 12)] {
            pos.board.set_coord(s, Coord::new(x, 7));
            pos.board.set_state(s, PState(STANDING));
        }
        pos.g.home_playing = true;
        pos.g.options |= crate::state::opt::ENABLE_GETTING_EVEN;
        pos.turn[1].apothecaries = 1;
        pos.players[ATT as usize].get_even = 1 << human | 1 << undead | 1 << orc;
        // D1 hates orcs already: not offered.
        pos.players[D1 as usize].hates = 1 << orc;
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        for (s, base) in [(D1, SERIOUS_INJURY), (D2, BADLY_HURT)] {
            let r = Injury { defender: s, mode: ApothecaryMode::Defender, base, attacker: ATT, kind: kind::BLOCK, request: true, armor_broken: true };
            am::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: r.pack() });
        }
        let mut c = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        assert_eq!(am::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        // The apothecaries dialog: no keyword answer.
        let m = Machine::at_decision(Stack::new(), e);
        assert_eq!(am::keyword_question(&c.pos, &e), None);
        assert!(listed(&m, &c).iter().all(|a| a.kind != act::KEYWORD_SELECTION));
        assert!(!crate::legal::prompt::decider(&m, &c.pos));
        assert_eq!(am::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(am::keyword_question(&c.pos, &e), Some((D1, 1 << human | 1 << undead)));
        let m = Machine::at_decision(Stack::new(), e);
        let mut list = listed(&m, &c);
        list.sort_by_key(|a| a.b);
        assert_eq!(list, vec![Action::new(act::KEYWORD_SELECTION, D1 as i16, human as i16), Action::new(act::KEYWORD_SELECTION, D1 as i16, undead as i16)]);
        // D1's coach (away) answers; the prompt is about D1.
        assert!(!crate::legal::prompt::decider(&m, &c.pos));
        assert_eq!(crate::legal::prompt::prompt(&m, &c).subject, D1);
    }

    /// A prayer's dialogs (forced2 `--legal`: 130 decider mismatches at StartGame) go to the
    /// praying team, the step's TEAM, not to the playing one.
    #[test]
    fn a_prayer_dialog_goes_to_the_praying_team() {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = crate::enums::TurnMode::StartGame;
        for (team, want) in [(1i16, false), (2, true)] {
            let mut e = Entry::new(StepId::Prayer);
            e.p[crate::steps::prayer::TEAM] = team;
            let m = Machine::at_decision(Stack::new(), e);
            assert_eq!(crate::legal::prompt::decider(&m, &pos), want, "team {team}");
        }
    }

    /// The Bretonnian Pastries offered on their own for a knocked-out player (forced2
    /// `--legal`: 30 misses at Apothecary): USE_INDUCEMENT of the pastries naming him (slot + 1)
    /// is listed and accepted.
    #[test]
    fn the_pastries_offer_lists_the_pastries_for_the_injured_player() {
        use crate::enums::{ApothecaryMode, ParamKey};
        use crate::injury::Injury;
        use crate::machine::{Flow, Param};
        use crate::pstate::{PState, KNOCKED_OUT, PRONE};
        use crate::steps::apothecary;
        const P: Slot = 3;
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(PRONE));
        pos.g.home_playing = true;
        pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        pos.turn[0].pastries_left = 1;
        let mut e = Entry::new(StepId::Apothecary);
        apothecary::set_param(&mut e, &Param { key: ParamKey::ApothecaryMode, v: ApothecaryMode::Attacker as i32 });
        let injury = Injury { defender: P, mode: ApothecaryMode::Attacker, base: KNOCKED_OUT, armor_broken: true, ..Injury::FALL };
        apothecary::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: injury.pack() });
        let mut c = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        assert_eq!(apothecary::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &c);
        let use_them = Action::new(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES, P as i16 + 1);
        assert!(list.contains(&use_them), "{list:?}");
        let mut s = Box::new(Scratch::new());
        assert_eq!(trial(&m, &c, use_them, &mut s), Trial::Accepted);
    }

    /// (m37 r12) The multiple block's apothecaries dialog with the pastries offered for a
    /// knock-out: USE_INDUCEMENT of the pastries naming that player is listed and accepted;
    /// for the other player (not offered them) it is not listed.
    #[test]
    fn the_multi_block_dialog_lists_the_pastries_it_offers() {
        use crate::enums::{ApothecaryMode, ParamKey};
        use crate::injury::Injury;
        use crate::machine::{Flow, Param};
        use crate::pstate::{PState, BADLY_HURT, KNOCKED_OUT, PRONE};
        use crate::steps::multi_block::apothecary_multiple as am;
        // Away players (the step's team; the home team plays).
        const P: Slot = 35;
        const Q: Slot = 36;
        let mut pos = Position::blank();
        for (s, x) in [(P, 5), (Q, 7)] {
            pos.board.set_coord(s, Coord::new(x, 5));
            pos.board.set_state(s, PState(PRONE));
        }
        pos.g.home_playing = true;
        pos.turn[1].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        pos.turn[1].pastries_left = 1;
        pos.turn[1].apothecaries = 1;
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        for (s, base) in [(P, KNOCKED_OUT), (Q, BADLY_HURT)] {
            let r = Injury { defender: s, mode: ApothecaryMode::Defender, base, armor_broken: true, request: true, ..Injury::FALL };
            am::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: r.pack() });
        }
        let mut c = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        assert_eq!(am::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(e.phase & 7 * am::PH_OFFER, am::PH_OFFER);
        let m = Machine::at_decision(Stack::new(), e);
        let pastries = |s: Slot| Action::new(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES, s as i16 + 1);
        let (mut c2, mut e2) = (Ctx { pos: c.pos.clone(), dice: c.dice.clone(), path: c.path }, e);
        assert_eq!(am::command(&mut c2, &mut e2, &pastries(P), &mut Box::new(Fx::new())), Flow::Continue);
        let mut s = Box::new(Scratch::new());
        assert_eq!(trial(&m, &c, pastries(P), &mut s), Trial::Accepted);
        let list = listed(&m, &c);
        assert!(list.contains(&pastries(P)) && !list.contains(&pastries(Q)), "{:?}", list.iter().map(|a| (a.kind, a.a, a.b)).collect::<Vec<_>>());
    }

    /// StepDwarfenWisdom's three waits (forced2 `--legal`: 480 misses, an empty list): the
    /// use-inducement dialog lists the type and the decline; the player choice every non-empty
    /// set of the eligible players up to the allowed number; DWARFEN_WISDOM mode the chosen
    /// players' placements.
    #[test]
    fn dwarfen_wisdom_lists_its_dialog_its_choice_and_its_placements() {
        use crate::machine::Flow;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::init_inducement::ty;
        use crate::steps::kickoff::dwarfen_wisdom as dw;
        let mut pos = Position::blank();
        // (Slots 25 and 30: past the low form's 20 bits, so the sets take the sparse and high
        // forms; 38 of 640 lists were unsupported before 12-27.)
        for (s, y) in [(0u8, 5i8), (25, 7), (30, 9)] {
            pos.board.set_coord(s, Coord::new(12, y));
            pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
        }
        pos.g.home_playing = true;
        pos.g.turn_mode = crate::enums::TurnMode::Kickoff;
        pos.turn[0].inducements = crate::state::ind::RESETUP;
        let mut e = Entry::new(StepId::DwarfenWisdom);
        let mut c = Ctx { pos, dice: SeededDice::new(5), path: crate::geom::Path::EMPTY };
        assert_eq!(dw::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let list = listed(&Machine::at_decision(Stack::new(), e), &c);
        assert!(list.contains(&Action::new(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0)), "{list:?}");
        assert!(list.iter().all(|a| matches!(a.kind, act::USE_INDUCEMENT | act::ACKNOWLEDGE)), "{list:?}");
        assert_eq!(dw::command(&mut c, &mut e, &Action::new(act::USE_INDUCEMENT, ty::DWARFEN_WISDOM, 0), &mut Box::new(Fx::new())), Flow::Continue);
        let k = dw::allowed(&e) as usize;
        assert!((1..=3).contains(&k));
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &c);
        assert!(list.iter().all(|a| a.kind == act::DWARFEN_WISDOM_CHOICE && (1..=k).contains(&a.path.len())), "{list:?}");
        assert_eq!(list.len() as u64, (1..=k as u64).map(|n| binomial(3, n)).sum::<u64>());
        let mut s = Box::new(Scratch::new());
        let one = list[0];
        assert_eq!(trial(&m, &c, one, &mut s), Trial::Accepted);
        assert_eq!(dw::command(&mut c, &mut e, &one, &mut Box::new(Fx::new())), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, crate::enums::TurnMode::DwarfenWisdom);
        let chosen = one.path.as_slice()[0].x as i16;
        let list = listed(&Machine::at_decision(Stack::new(), e), &c);
        let placements: Vec<_> = list.iter().filter(|a| a.kind == act::PLACE_PLAYER).collect();
        assert!(!placements.is_empty());
        assert!(placements.iter().all(|a| a.a == chosen), "{placements:?}");
    }

    /// StepTrapDoor's re-roll offer with the Team Mascot of the re-roll team on offer (no team
    /// re-roll left): the re-roll answers, the mascot's named answer among them.
    #[test]
    fn the_trap_door_offer_lists_the_mascot_when_it_is_on_offer() {
        use crate::machine::Flow;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::trap_door;
        let mut pos = Position::blank();
        let at = trap_door::TRAP_DOOR_SQUARES[0];
        pos.board.set_coord(3, at);
        pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = 3;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.trap_doors = true;
        pos.g.home_playing = true;
        pos.g.turn_mode = crate::enums::TurnMode::Regular;
        pos.turn[0].rerolls = 0;
        pos.turn[0].inducements |= crate::state::ind::MASCOT;
        let mut e = Entry::new(StepId::TrapDoor);
        e.p[trap_door::PLAYER] = 3 + 1;
        let (e, ctx) = (1..400u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = e;
                let mut fx = Box::new(Fx::new());
                (trap_door::start(&mut c, &mut e2, &mut fx) == Flow::Continue).then_some((e2, c))
            })
            .expect("a failed trap door roll");
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &ctx);
        let mascot = Action::new(act::USE_RE_ROLL, crate::reroll::named::TEAM_MASCOT as i16, 0);
        assert!(list.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)), "{list:?}");
        assert!(list.contains(&mascot), "{list:?}");
        let mut s = Box::new(Scratch::new());
        assert_eq!(trial(&m, &ctx, mascot, &mut s), Trial::Accepted);
    }

    /// StepLookIntoMyEyes: a failed roll with a team re-roll waits on the offer (the re-roll
    /// answers listed, no ACKNOWLEDGE); declined, the information dialog waits and lists
    /// ACKNOWLEDGE alone. The declaration is listed for a player with the skill (12-27, the
    /// reach lane's port).
    #[test]
    fn look_into_my_eyes_lists_its_offer_its_dialog_and_its_declaration() {
        use crate::machine::{Flow, Fx};
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::steps::look_into_my_eyes::look_into_my_eyes as lime;
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::LookIntoMyEyes);
        pos.players[0].set_skills(skills);
        // The declaration at the selection.
        let (m, ctx) = at(StepId::InitSelecting, pos);
        assert!(listed(&m, &ctx).contains(&Action::new(act::ACTIVATE, 0, PlayerAction::LookIntoMyEyes as i16)));
        // The ball carrier next to him.
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.board.set_state(32, PState(STANDING | BIT_ACTIVE));
        pos.g.ball = Coord::new(11, 7);
        pos.g.ball_in_play = true;
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.defender = 32;
        pos.turn[0].rerolls = 1;
        let (e, ctx) = (1..400u64)
            .find_map(|seed| {
                let mut c = Ctx { pos, dice: SeededDice::new(seed), path: crate::geom::Path::EMPTY };
                let mut e2 = Entry::new(StepId::LookIntoMyEyes);
                let mut fx = Box::new(Fx::new());
                (lime::start(&mut c, &mut e2, &mut fx) == Flow::Continue && e2.phase & lime::PH_ACK == 0).then_some((e2, c))
            })
            .expect("a failed roll with the offer");
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &ctx);
        assert!(list.contains(&Action::new(act::DECLINE_RE_ROLL, 0, 0)), "{list:?}");
        assert!(list.iter().all(|a| matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL)), "{list:?}");
        // Declined: the dialog.
        let mut c = ctx;
        let mut e2 = e;
        let mut fx = Box::new(Fx::new());
        assert_eq!(lime::command(&mut c, &mut e2, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(e2.phase & lime::PH_ACK, lime::PH_ACK);
        let m = Machine::at_decision(Stack::new(), e2);
        assert_eq!(listed(&m, &c), [Action::new(act::ACKNOWLEDGE, 0, 0)]);
    }

    /// (m37 r10) The star oracle's eight InitSelecting misses: a player with Catch of the Day
    /// declares it at the selection (StepInitSelecting's skill-action arm, the dispatch alone).
    #[test]
    fn catch_of_the_day_is_declared_at_the_selection() {
        let mut pos = two_players();
        let (m, ctx) = at(StepId::InitSelecting, pos);
        let a = Action::new(act::ACTIVATE, 0, PlayerAction::CatchOfTheDay as i16);
        assert!(!listed(&m, &ctx).contains(&a));
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::CatchOfTheDay);
        pos.players[0].set_skills(skills);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        assert!(listed(&m, &ctx).contains(&a), "{:?}", listed(&m, &ctx));
    }

    /// A chain of three pushes: the player the fourth push moves stands four squares from the
    /// attacker, so his free squares lie past the ring of three around the attacker; they are
    /// listed and taken (full matrix, the one Pushback miss).
    #[test]
    fn a_long_chain_push_lists_the_squares_next_to_the_last_pushed_player() {
        use crate::enums::ParamKey;
        use crate::geom::Dir;
        use crate::machine::{Flow, Param};
        use crate::pstate::{PState, BIT_ACTIVE, MOVING, STANDING};
        use crate::steps::pushback;
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = 1;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 40;
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(MOVING | BIT_ACTIVE));
        let mut s = 40u8;
        for x in 6..=9i8 {
            for y in [4i8, 5, 6] {
                if x == 6 && y != 5 {
                    continue;
                }
                pos.board.set_coord(s, Coord::new(x, y));
                pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
                s += 1;
            }
        }
        let mut c = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::Pushback);
        let square = pushback::square_word(Coord::new(6, 5), Dir::East, true, false, false);
        pushback::set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: square as i32 });
        pushback::set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(pushback::start(&mut c, &mut e, &mut fx), Flow::Continue);
        for x in [7i8, 8, 9] {
            let a = Action::new(act::PUSH_TO, Coord::new(x, 5).pack(), 0);
            assert_eq!(pushback::command(&mut c, &mut e, &a, &mut fx), Flow::Continue, "push to ({x}, 5)");
        }
        let m = Machine::at_decision(Stack::new(), e);
        let list = listed(&m, &c);
        let mut sc = Box::new(Scratch::new());
        for y in [4i8, 5, 6] {
            let a = Action::new(act::PUSH_TO, Coord::new(10, y).pack(), 0);
            assert!(list.contains(&a), "(10, {y}) not listed");
            assert_eq!(trial(&m, &c, a, &mut sc), Trial::Accepted);
        }
    }

    fn at(step: StepId, pos: Position) -> (Machine<Action>, Ctx<SeededDice>) {
        (Machine::at_decision(Stack::new(), Entry::new(step)), Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY })
    }

    #[test]
    fn a_kick_off_lists_every_square() {
        let (m, ctx) = at(StepId::Kickoff, two_players());
        let list = checked(&m, &ctx, false);
        assert_eq!(list.len(), SQUARES);
        assert!(list.iter().all(|a| a.kind == act::KICK_BALL));
    }

    /// (12-30) The wizard's spell dialog: the direct list reads the spells alike (one trial)
    /// and equals the trial oracle's: the cancel and every spell on every square.
    #[test]
    fn the_wizard_lists_every_spell_on_every_square() {
        big_stack(wizard_case);
    }

    fn wizard_case() {
        let mut pos = two_players();
        pos.g.turn_mode = crate::enums::TurnMode::Wizard;
        let (m, ctx) = at(StepId::Wizard, pos);
        let list = checked(&m, &ctx, false);
        let spells = (crate::seqs::special_effect_key::ZAP - crate::seqs::special_effect_key::LIGHTNING + 1) as usize;
        assert_eq!(list.len(), 1 + spells * SQUARES, "{list:?}");
        assert!(list.contains(&Action::new(act::ACKNOWLEDGE, 0, 0)));
    }

    /// (12-30) A pass-block move and a kick-off return at StepInitMoving: the direct list
    /// shares one trial among the routes of a first step (StepInitMoving reads a path by its
    /// first square: a move square, under has_move_left's 3-square cap and the kick-off-return
    /// half rule, or the end of the move) and equals the trial oracle's, which tries every
    /// route. (A first step out of the own half at a kick-off return ends the action, which
    /// changes the game: listed by both.)
    #[test]
    fn a_capped_move_lists_the_routes_of_the_move_squares() {
        big_stack(capped_move_case);
    }

    fn capped_move_case() {
        for mode in [crate::enums::TurnMode::PassBlock, crate::enums::TurnMode::KickoffReturn] {
            let mut pos = two_players();
            pos.board.set_coord(0, Coord::new(12, 3));
            pos.acting.slot = 0;
            pos.acting.action = Some(PlayerAction::Move);
            pos.g.turn_mode = mode;
            let (m, ctx) = at(StepId::InitMoving, pos);
            let list = checked(&m, &ctx, false);
            assert!(list.iter().any(|a| a.kind == act::MOVE), "{mode:?}");
        }
    }

    /// (m37 r8) The early-stop tests use their own tiny set (the coin choice and the weather), so
    /// they hold whatever kinds the generated table puts in the set; the receive choice below
    /// them waits at its start and is outside the tiny set.
    const TINY_EARLY_SET: &[StepId] = &[StepId::CoinChoice, StepId::Weather];
    const BELOWS: [Option<StepId>; 2] = [None, Some(StepId::ReceiveChoice)];

    /// (m37 r7) The early stop: while the table holds a blocking post-die site (a test-only
    /// table, `EARLY_FORCE_SETTLED` false) no trial stops, and the probe names the nearest kind
    /// outside the early-stop set; with the verdict settled at the first die (the generated
    /// table since m37 r19: no blocking site, `EARLY_STOP_ALL` true, the stop on by default) the
    /// coin choice (its command draws the coin) stops at the first step after the die, accepted,
    /// as the whole run is (a debug build runs it to its end and asserts so), whatever lies
    /// below. The lists are the same either way.
    #[test]
    fn a_trial_stops_at_its_first_die_only_when_the_table_is_settled() {
        assert_eq!(early_stop::EARLY_STOP_ALL, early_stop::BLOCKING_POST_DIE_SITES == 0);
        assert!(
            early_stop::EARLY_STOP_ALL,
            "a blocking post-die site is back in the table: the early stop is off by default again"
        );
        assert!(Scratch::new().early, "the switch follows EARLY_STOP_ALL");
        assert!(settled_at_first_die(), "the generated table is settled");
        EARLY_TEST_SET.with(|s| s.set(Some(TINY_EARLY_SET)));
        let a = Action::new(act::COIN_CHOICE, 1, 0);
        // A table with a blocking site (test-only), then the generated one (settled).
        for forced in [Some(false), None] {
            EARLY_FORCE_SETTLED.with(|f| f.set(forced));
            let forced = forced.is_none();
            let ctx = Ctx { pos: two_players(), dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
            let mut s = Box::new(Scratch::new());
            let mut buf = Box::new(LegalBuf::new());
            let mut on = Box::new(LegalBuf::new());
            for below in BELOWS {
                let mut stack = Stack::new();
                if let Some(k) = below {
                    assert!(stack.push(Entry::new(k)));
                }
                assert!(stack.push(Entry::new(StepId::Weather)));
                let m = Machine::at_decision(stack, Entry::new(StepId::CoinChoice));
                s.early = false;
                s.early_stops = 0;
                assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{below:?}");
                assert_eq!(s.early_stops, 0);
                assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
                s.early = true;
                s.early_probe = true;
                s.early_nearest = [0; 256];
                assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{below:?}");
                if forced {
                    assert_eq!(s.early_stops, 1, "{below:?}");
                } else {
                    assert_eq!(s.early_stops, 0);
                    if let Some(k) = below {
                        assert_eq!(s.early_nearest[k as usize], 1);
                    }
                }
                assert_eq!(legal(&m, &ctx, &mut on, &mut s), Status::Listed);
                assert_eq!(on.as_slice(), buf.as_slice(), "{below:?}");
                s.early_probe = false;
            }
        }
        EARLY_FORCE_SETTLED.with(|f| f.set(None));
        EARLY_TEST_SET.with(|s| s.set(None));
    }

    /// The round-6 form of the test above, kept for the probe's counts: the probe runs only
    /// while a blocking site is in the table (a test-only table since m37 r19).
    #[test]
    fn the_early_probe_names_the_nearest_kind_outside_the_set() {
        EARLY_FORCE_SETTLED.with(|f| f.set(Some(false)));
        EARLY_TEST_SET.with(|s| s.set(Some(TINY_EARLY_SET)));
        let a = Action::new(act::COIN_CHOICE, 1, 0);
        let ctx = Ctx { pos: two_players(), dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let mut s = Box::new(Scratch::new());
        let mut buf = Box::new(LegalBuf::new());
        let mut on = Box::new(LegalBuf::new());
        for below in BELOWS {
            let mut stack = Stack::new();
            if let Some(k) = below {
                assert!(stack.push(Entry::new(k)));
            }
            assert!(stack.push(Entry::new(StepId::Weather)));
            let m = Machine::at_decision(stack, Entry::new(StepId::CoinChoice));
            s.early = false;
            s.early_stops = 0;
            assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{below:?}");
            assert_eq!(s.early_stops, 0);
            assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
            s.early = true;
            s.early_probe = true;
            s.early_nearest = [0; 256];
            s.early_no_step = 0;
            assert_eq!(trial(&m, &ctx, a, &mut s), Trial::Accepted, "{below:?}");
            match below {
                None => assert_eq!((s.early_stops, s.early_nearest.iter().sum::<u32>()), (0, 0)),
                Some(k) => {
                    assert_eq!(s.early_stops, 0);
                    assert_eq!(s.early_nearest[k as usize], 1);
                }
            }
            assert_eq!(legal(&m, &ctx, &mut on, &mut s), Status::Listed);
            assert_eq!(on.as_slice(), buf.as_slice(), "{below:?}");
            s.early_probe = false;
        }
        EARLY_FORCE_SETTLED.with(|f| f.set(None));
        EARLY_TEST_SET.with(|s| s.set(None));
    }

    #[test]
    fn the_coin_and_the_receive_choice_list_both_answers() {
        for (step, kind) in [(StepId::CoinChoice, act::COIN_CHOICE), (StepId::ReceiveChoice, act::RECEIVE_CHOICE)] {
            let (m, ctx) = at(step, two_players());
            let list = checked(&m, &ctx, false);
            assert_eq!(list.len(), 2, "{step:?}");
            assert!(list.iter().all(|a| a.kind == kind));
        }
    }

    /// The selection, then the declared MOVE: the direct lists equal the trial lists at both;
    /// the declared player's list holds his routes and the deselect, not his MOVE again.
    #[test]
    fn a_declared_mover_lists_routes_and_the_deselect() {
        // (At the bare selection the trial of a declaration that ends at once sees the select
        // sequence pushed again on an empty stack, a change a real stack does not show: the
        // direct list is checked for soundness only.)
        let (mut m, mut ctx) = at(StepId::InitSelecting, two_players());
        let select = checked(&m, &ctx, true);
        let declare = Action::new(act::ACTIVATE, 0, PlayerAction::Move as i16);
        assert!(select.contains(&declare));
        assert!(select.contains(&Action::new(act::END_TURN, 0, 0)));
        // The away player is not on the active team.
        assert!(!select.iter().any(|a| a.kind == act::ACTIVATE && a.a == 32));
        let mut fx = Fx::new();
        assert_eq!(m.apply::<Bb25<SeededDice>>(&mut ctx, declare, &mut fx), Halt::Decision);
        assert_eq!(ctx.pos.acting.slot, 0);
        let declared = checked(&m, &ctx, false);
        assert!(declared.iter().any(|a| a.kind == act::MOVE));
        assert!(declared.contains(&Action::new(act::END_PLAYER_ACTION, 0, 0)));
        assert!(!declared.contains(&declare));
    }

    #[test]
    fn a_setup_lists_every_free_square_of_the_half_for_a_reserve() {
        use crate::pstate::{PState, RESERVE};
        let mut pos = two_players();
        pos.board.set_coord(1, Coord::new(crate::geom::RSV_HOME_X, 1));
        pos.board.set_state(1, PState(RESERVE));
        pos.players[1] = pos.players[0];
        pos.g.team_players[0] = 2;
        pos.g.home_playing = true;
        // The second setup of the kick-off (the first would hand over to the other team and run
        // on past the bare stack): one player on the pitch and one in the reserve is not a
        // legal formation, so the confirm is refused.
        pos.g.setup_offense = true;
        let (m, ctx) = at(StepId::Setup, pos);
        let list = checked(&m, &ctx, true);
        assert!(!list.iter().any(|a| a.kind == act::CONFIRM_SETUP));
        let placements = list.iter().filter(|a| a.kind == act::PLACE_PLAYER).count();
        // Players 0 (on the pitch) and 1 (in the reserve) to the 194 free squares of the half,
        // and player 0 back to the reserve's first free row (row 1 holds player 1).
        assert_eq!(placements, 2 * 194 + 1);
        assert!(list.contains(&Action::new(act::PLACE_PLAYER, 0, Coord::new(crate::geom::RSV_HOME_X, 0).pack())));
    }

    /// The reserve-box form of a player+square code round-trips; other box squares have no code.
    #[test]
    fn a_placement_back_to_the_reserve_round_trips() {
        let buf = LegalBuf::new();
        for y in [0i8, 5, RESERVE_ROWS as i8 - 1] {
            let a = Action::new(act::PLACE_PLAYER, 40, Coord::new(crate::geom::RSV_HOME_X, y).pack());
            assert_eq!(decode(encode(&a).unwrap(), &buf), a);
        }
        assert_eq!(encode(&Action::new(act::PLACE_PLAYER, 40, Coord::new(crate::geom::RSV_HOME_X, RESERVE_ROWS as i8).pack())), None);
        assert_eq!(encode(&Action::new(act::PLACE_PLAYER, 40, Coord::new(crate::geom::KO_HOME_X, 0).pack())), None);
    }

    /// A jumping mover at StepInitMoving: his moves are the jump squares, one step each, with
    /// the jump roll's probability; direct = trial.
    #[test]
    fn a_jumping_mover_lists_the_jump_squares() {
        use crate::pstate::{PState, PRONE};
        let mut pos = two_players();
        // A prone opponent next to him: a jump over him is valid.
        pos.board.set_coord(33, Coord::new(11, 7));
        pos.board.set_state(33, PState(PRONE));
        pos.players[33] = pos.players[32];
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Move);
        pos.acting.set_flag(crate::state::ap::JUMPING, true);
        let (m, ctx) = at(StepId::InitMoving, pos);
        let mut squares = ctx.pos;
        crate::moves::update_move_squares(&mut squares, true).unwrap();
        let want: Vec<Coord> = squares.move_squares.as_slice().iter().map(|m| m.c).collect();
        assert!(!want.is_empty());
        let list = listed(&m, &ctx);
        let paths: Vec<&crate::geom::Path> = list.iter().filter(|a| a.kind == act::MOVE).map(|a| &a.path).collect();
        // Every route starts with a jump; the one-step routes are the jump squares.
        assert!(paths.iter().all(|p| want.contains(&p.as_slice()[0])));
        let mut g: Vec<Coord> = paths.iter().filter(|p| p.len() == 1).map(|p| p.as_slice()[0]).collect();
        let mut w = want.clone();
        w.sort_by_key(|c| c.index());
        g.sort_by_key(|c| c.index());
        assert_eq!(g, w);
        assert!(want.iter().all(|c| c.distance_in_steps(Coord::new(10, 7)) == 2));
        // The move goes on after the jump (agents' paths, skill set probe).
        assert!(paths.iter().any(|p| p.len() > 1));
    }

    /// StepSwarming: the swarming team's reserve and its active player on the pitch, to every
    /// free square of its half, as the setup lists them; not the other team's player.
    #[test]
    fn a_swarming_lists_the_reserve_and_the_placed_players() {
        use crate::pstate::{PState, RESERVE};
        let mut pos = two_players();
        pos.board.set_coord(1, Coord::new(crate::geom::RSV_HOME_X, 1));
        pos.board.set_state(1, PState(RESERVE));
        pos.players[1] = pos.players[0];
        pos.g.team_players[0] = 2;
        pos.g.turn_mode = crate::enums::TurnMode::Swarming;
        let (m, ctx) = at(StepId::Swarming, pos);
        let list = listed(&m, &ctx);
        let placements: Vec<_> = list.iter().filter(|a| a.kind == act::PLACE_PLAYER).collect();
        assert_eq!(placements.len(), 2 * 194);
        assert!(placements.iter().all(|a| a.a == 0 || a.a == 1));
    }

    /// StepMvp: a team of four eligible players and two nominations lists every set of one or
    /// two of them.
    #[test]
    fn an_mvp_nomination_lists_the_sets_of_the_size_asked() {
        use crate::pstate::{PState, STANDING};
        use crate::steps::end_game::mvp;
        let mut pos = two_players();
        for s in 0..4u8 {
            pos.board.set_state(s, PState(STANDING));
        }
        pos.g.team_players = [4, 1];
        pos.g.mvp_nominations = 2;
        let mut e = Entry::new(StepId::Mvp);
        e.p[mvp::HOME_MVPS] = 1;
        e.p[mvp::AWAY_MVPS] = 1;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let list = listed(&m, &ctx);
        // (12-29) The six pairs: the dialog asks for exactly two; a single is never sent.
        assert_eq!(list.len(), 6);
        assert!(list.iter().all(|a| a.kind == act::MVP_NOMINATION && a.path.len() == 2));
        let mut single = list[0].clone();
        single.path = crate::steps::pick_me_up::selection(&[0]).unwrap();
        assert!(client_never_sends(&ctx.pos, &single));
        assert!(!client_never_sends(&ctx.pos, &list[0]));
        assert_eq!(binomial(16, 6), 8008);
        // (m37 r10) The parked wait (the engine waits without a prompt): nothing listed.
        let mut e = e;
        e.phase |= mvp::PH_PARKED;
        let m = Machine::at_decision(Stack::new(), e);
        assert!(listed(&m, &ctx).is_empty());
    }

    /// (12-29) StepMvp for a team of 25 whose eligible players are slots 0-3 and 20-24: the
    /// sets of six that span both ends have no plain code and get the indexed form; each
    /// decodes to its own six eligible players and encodes back against its list.
    #[test]
    fn an_mvp_nomination_over_a_wide_roster_uses_the_indexed_form() {
        use crate::pstate::{PState, STANDING};
        use crate::steps::end_game::mvp;
        let mut pos = two_players();
        for s in 0..25u8 {
            pos.board.set_state(s, PState(STANDING));
        }
        pos.g.team_players = [25, 1];
        pos.g.mvp_nominations = 6;
        pos.g.mvp_ineligible[0] = 0xffff << 4;
        let mut e = Entry::new(StepId::Mvp);
        e.p[mvp::HOME_MVPS] = 1;
        e.p[mvp::AWAY_MVPS] = 1;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        assert_eq!(buf.n, binomial(9, 6) as usize);
        let eligible = 0xf | 0x1f << 20;
        let mut masks = std::collections::BTreeSet::new();
        let mut indexed = 0;
        for &c in buf.as_slice() {
            let a = decode(c, &buf);
            assert_eq!(a.path.len(), 6);
            let mask = a.path.as_slice().iter().fold(0u32, |m, p| m | 1 << p.x);
            assert_eq!(mask & !eligible, 0);
            assert!(masks.insert(mask));
            assert_eq!(encode_in(&a, &buf), Some(c));
            if is_indexed(c) {
                indexed += 1;
                assert_eq!(encode(&a), None);
            } else {
                assert_eq!(encode(&a), Some(c));
            }
        }
        // Four low and five high eligible slots: every set of six holds both, and six players
        // spanning slots below HIGH_BASE and past PLAYER_BITS have no plain code.
        assert_eq!(indexed, buf.n);
        assert_eq!(buf.n_sets, buf.n);
        // Indexes in rising mask value within the set of subsets.
        assert!(buf.sets[..buf.n_sets].windows(2).all(|w| w[0] < w[1]));
        assert!(!buf.truncated());
    }

    /// (12-29) StepMvp over 20 eligible players (C(20, 6) = 38,760 > CAP): the first CAP sets
    /// of six in rising mask value, the list marked truncated; every listed code is a set of
    /// six eligible players. A list that fits is not marked.
    #[test]
    fn an_mvp_nomination_over_twenty_eligible_lists_the_first_sets_truncated() {
        use crate::pstate::{PState, STANDING};
        use crate::steps::end_game::mvp;
        let mut pos = two_players();
        for s in 0..20u8 {
            pos.board.set_state(s, PState(STANDING));
        }
        pos.g.team_players = [20, 1];
        pos.g.mvp_nominations = 6;
        pos.g.mvp_ineligible[0] = 0;
        let mut e = Entry::new(StepId::Mvp);
        e.p[mvp::HOME_MVPS] = 1;
        e.p[mvp::AWAY_MVPS] = 1;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        assert!(buf.truncated());
        assert_eq!(buf.n, CAP);
        let masks: Vec<u32> = buf
            .as_slice()
            .iter()
            .map(|&c| decode(c, &buf).path.as_slice().iter().fold(0u32, |m, p| m | 1 << p.x))
            .collect();
        assert!(masks.iter().all(|m| m.count_ones() == 6 && m & !0xfffff == 0));
        assert!(masks.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(masks[0], 0x3f);
        // The next list resets the mark.
        let mut pos = ctx.pos;
        pos.g.mvp_nominations = 2;
        let ctx = Ctx { pos, ..ctx };
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        assert!(!buf.truncated());
        assert_eq!(buf.n, binomial(20, 2) as usize);
    }

    /// (12-29) The indexed form changes no existing code: every plain player-set code decodes
    /// the same whatever the side table holds, no plain code has both bits 21 and 22, and a
    /// code of every other form decodes the same with a full table.
    #[test]
    fn the_indexed_form_leaves_every_existing_code_unchanged() {
        let empty = Box::new(LegalBuf::new());
        let mut full = Box::new(LegalBuf::new());
        full.n_sets = CAP;
        for (i, s) in full.sets.iter_mut().enumerate() {
            *s = (i as u32).wrapping_mul(0x9e37_79b9);
        }
        let mut x = 0x1234_5678u32;
        for kind in 0..=255u8 {
            if matches!(form(kind), Form::Route | Form::NoCode) {
                continue;
            }
            for _ in 0..2000 {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let mut c = (kind as u32) << 24 | (x & 0xff_ffff);
                if form(kind) == Form::Players && c & PLAYERS_INDEXED == PLAYERS_INDEXED {
                    c &= !PLAYERS_HIGH;
                }
                assert!(!is_indexed(c));
                let (a, b) = (decode(c, &empty), decode(c, &full));
                assert_eq!(a, b, "kind {kind} code {c:#x}");
            }
        }
        // players_code never makes the indexed combination.
        for mask in [0u32, 1, 0xfffff, 0xfff << 20, 0xf | 1 << 25, 1 << 31 | 1, 0x7 << 18] {
            if let Some(c) = players_code(act::MVP_NOMINATION, 1, 0, mask) {
                assert!(!is_indexed(c), "{mask:#x}");
            }
        }
        for mask in 0u32..(1 << 12) {
            let spread = (mask & 0x3f) | (mask >> 6) << 22;
            if let Some(c) = players_code(act::ARGUE_PLAYERS, 0, 1, spread) {
                assert!(!is_indexed(c));
                assert_eq!(players_of(c), (0, spread));
            }
        }
    }

    /// (12-29) A fixed roster of at most PLAYER_BITS players never sees an indexed code: every
    /// player set of such a team has a plain code.
    #[test]
    fn a_roster_of_twenty_has_no_indexed_set() {
        for mask in (0u32..(1 << 20)).step_by(7) {
            let c = players_code(act::KICKOFF_CHOICE, 1, 0, mask).expect("a plain code");
            assert!(!is_indexed(c));
        }
    }

    /// (m37 r12) StepDoubleStrength with two Dauntless successes: the INDOMITABLE player
    /// choice, where the engine waits without an agent prompt. Nothing is listed (the dialog
    /// rule). With one success, both Indomitable answers.
    #[test]
    fn the_indomitable_player_choice_lists_nothing() {
        use crate::steps::multi_block::{double_strength, pair_of};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Indomitable);
        pos.players[0].set_skills(skills);
        pos.acting.slot = 0;
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::DoubleStrength);
        e.p[double_strength::PLAYERS] = pair_of(1, NO_SLOT);
        let m = Machine::at_decision(Stack::new(), e);
        assert_eq!(listed(&m, &ctx).len(), 2);
        e.p[double_strength::PLAYERS] = pair_of(1, 2);
        let m = Machine::at_decision(Stack::new(), e);
        assert!(listed(&m, &ctx).is_empty());
    }

    /// StepPickMeUp: every set of the players left, the empty one included.
    #[test]
    fn a_pick_me_up_lists_every_set_of_the_players_left() {
        use crate::pstate::{PState, PRONE};
        use crate::steps::pick_me_up::PLAYERS;
        let mut pos = two_players();
        for s in [32u8, 34] {
            pos.board.set_coord(s, Coord::new(20, s as i8 - 30));
            pos.board.set_state(s, PState(PRONE));
        }
        let mut e = Entry::new(StepId::PickMeUp);
        e.p[PLAYERS] = 0b101;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let list = checked(&m, &ctx, true);
        assert_eq!(list.len(), 4);
        let sizes: Vec<usize> = list.iter().map(|a| a.path.len()).collect();
        assert_eq!(sizes, vec![0, 1, 1, 2]);
    }

    /// StepInitMoving of a declared MOVE in the open: the routes (the far square at six steps
    /// sure, seven with a rush), the end of the action and of the turn; direct = trial.
    #[test]
    fn a_mover_lists_his_routes_and_the_ends() {
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Move);
        let (m, ctx) = at(StepId::InitMoving, pos);
        let list = checked(&m, &ctx, false);
        assert!(list.contains(&Action::new(act::END_PLAYER_ACTION, 0, 0)));
        assert!(list.contains(&Action::new(act::END_TURN, 0, 0)));
        let to = |x, y| list.iter().filter(|a| a.kind == act::MOVE && a.path.as_slice().last() == Some(&Coord::new(x, y))).count();
        assert_eq!(to(4, 7), 1, "six squares west: one route");
        assert_eq!(to(3, 7), 1, "seven: a rush");
        assert_eq!(to(1, 7), 0, "nine: out of reach");
    }

    /// A mover holding the ball with the bb2025 skill Fumblerooski (`canDropBall`): the list holds
    /// the client's command, `UseSkill { Fumblerooskie, true }`, which drops the ball; the trial
    /// oracle agrees. (12-27: the 32 Fumblerooskie misses of the full matrix.)
    #[test]
    fn a_fumblerooski_carrier_lists_the_fumblerooskie_command() {
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Fumblerooski);
        pos.players[0].set_skills(skills);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        let drop = Action::new(act::USE_SKILL, 1, SkillId::Fumblerooskie as i16);
        for step in [StepId::InitMoving, StepId::InitSelecting] {
            let (m, ctx) = at(step, pos);
            let list = checked(&m, &ctx, true);
            assert_eq!(list.iter().filter(|a| **a == drop).count(), 1, "{step:?}");
            assert_eq!(oracle_list(&m, &ctx).iter().filter(|a| **a == drop).count(), 1, "{step:?}");
        }
        // Without the ball: not listed.
        pos.g.ball = Coord::new(3, 3);
        let (m, ctx) = at(StepId::InitMoving, pos);
        assert!(!checked(&m, &ctx, true).contains(&drop));
        assert!(!oracle_list(&m, &ctx).contains(&drop));
    }

    /// (12-30) The Iron Man prayer's dialog: the direct list (the dialog's mode only, the
    /// skills read alike) equals the oracle's, every code tried: the player choices of its mode
    /// (nobody and each player), none of another mode, and the skill answers the second run
    /// takes whatever the skill (prayer.rs `second_run`).
    #[test]
    fn the_iron_man_prayer_lists_its_dialog() {
        big_stack(|| {
            use crate::pstate::{PState, RESERVE};
            use crate::steps::prayer::{entry, mode, roll, FIRST_RUN};
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.g.team_players = [2, 0];
            for slot in 0..2u8 {
                pos.board.set_state(slot, PState(RESERVE));
                pos.players[slot as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 8], SkillSet([0; 4]), crate::props::PropSet::EMPTY);
            }
            let mut e = entry(roll::IRON_MAN, true);
            e.p[FIRST_RUN] = 0;
            let m = Machine::at_decision(Stack::new(), e);
            let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
            let list = checked(&m, &ctx, false);
            let choice = |a: &Action| a.kind == act::PRAYER_CHOICE;
            assert!(list.iter().filter(|a| choice(a)).all(|a| a.b == mode::IRON_MAN), "{list:?}");
            assert_eq!(list.iter().filter(|a| choice(a)).count(), 3, "{list:?}");
            assert_eq!(list.iter().filter(|a| a.kind == act::SELECT_SKILL).count(), SkillId::COUNT);
        });
    }

    /// (12-30) My Ball cancels canDropBall: the client offers Fumblerooskie on
    /// `UtilCards.hasUncanceledSkillWithProperty(player, canDropBall)` (LogicModule
    /// `isFumblerooskieAvailable` :579-582, UtilCards :47-53), so a carrier with Fumblerooski
    /// and My Ball is not offered it (the step would take it: client_never_sends).
    #[test]
    fn my_ball_cancels_the_fumblerooskie_command() {
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Fumblerooski);
        skills.insert(SkillId::MyBall);
        pos.players[0].set_skills(skills);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Move);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        let drop = Action::new(act::USE_SKILL, 1, SkillId::Fumblerooskie as i16);
        assert!(client_never_sends(&pos, &drop));
        for step in [StepId::InitMoving, StepId::InitSelecting] {
            let (m, ctx) = at(step, pos);
            assert!(!checked(&m, &ctx, true).contains(&drop), "{step:?}");
            assert!(!oracle_list(&m, &ctx).contains(&drop), "{step:?}");
        }
    }

    /// (12-30) My Ball (preventRegularPassAction, preventRegularHandOverAction) and Unsteady
    /// (preventSecureTheBallAction): properties only the client's LogicModule reads
    /// (`isPassActionAvailable` :382, `isHandOverActionAvailable` :404,
    /// `isSecureTheBallActionAvailable` :340; bb2025 SelectLogicModule :311-321, :362), the
    /// server's StepInitSelecting not: the list leaves the declarations out, in every form, and
    /// lists them without the skill.
    #[test]
    fn my_ball_and_unsteady_leave_out_the_ball_declarations() {
        fn on(c: &Action, a: PlayerAction) -> bool {
            matches!(c.kind, act::ACTIVATE | act::ACTIVATE_WITH_TARGET) && c.a == 0 && (c.b & 0xff) == a as i16
        }
        big_stack(|| {
            let passes = [PlayerAction::Pass, PlayerAction::PassMove, PlayerAction::HailMaryPass, PlayerAction::HandOver, PlayerAction::HandOverMove];
            // The carrier, a team-mate in reach.
            let carrier = |skill: Option<SkillId>| {
                let mut pos = two_players();
                pos.board.set_coord(1, Coord::new(8, 3));
                pos.board.set_state(1, crate::pstate::PState(crate::pstate::STANDING | crate::pstate::BIT_ACTIVE));
                pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), crate::props::PropSet::EMPTY);
                let mut skills = SkillSet([0; 4]);
                if let Some(s) = skill {
                    skills.insert(s);
                }
                pos.players[0].set_skills(skills);
                pos.g.ball = Coord::new(10, 7);
                pos.g.ball_in_play = true;
                pos
            };
            let (m, ctx) = at(StepId::InitSelecting, carrier(None));
            let list = checked(&m, &ctx, true);
            assert!(list.iter().any(|c| on(c, PlayerAction::PassMove)), "{list:?}");
            assert!(list.iter().any(|c| on(c, PlayerAction::HandOverMove)), "{list:?}");
            let (m, ctx) = at(StepId::InitSelecting, carrier(Some(SkillId::MyBall)));
            let list = checked(&m, &ctx, true);
            let oracle = oracle_list(&m, &ctx);
            for a in passes {
                assert!(!list.iter().any(|c| on(c, a)), "{a:?} {list:?}");
                assert!(!oracle.iter().any(|c| on(c, a)), "{a:?}");
                assert!(client_never_sends(&ctx.pos, &Action::new(act::ACTIVATE, 0, a as i16)), "{a:?}");
            }
            assert!(list.iter().any(|c| on(c, PlayerAction::Move)));
            // Secure the ball: the ball loose and moving, nobody two squares away.
            let loose = |skill: Option<SkillId>| {
                let mut pos = carrier(skill);
                pos.g.ball = Coord::new(12, 7);
                pos.g.ball_moving = true;
                pos
            };
            let (m, ctx) = at(StepId::InitSelecting, loose(None));
            let without = checked(&m, &ctx, true).iter().filter(|c| on(c, PlayerAction::SecureTheBall)).count();
            let (m, ctx) = at(StepId::InitSelecting, loose(Some(SkillId::Unsteady)));
            let list = checked(&m, &ctx, true);
            assert!(!list.iter().any(|c| on(c, PlayerAction::SecureTheBall)), "{list:?}");
            assert!(!oracle_list(&m, &ctx).iter().any(|c| on(c, PlayerAction::SecureTheBall)));
            assert!(client_never_sends(&ctx.pos, &Action::new(act::ACTIVATE, 0, PlayerAction::SecureTheBall as i16)));
            assert!(without >= 1, "secure the ball is listed without Unsteady");
        });
    }

    /// A kick-off return and a pass block: the selection lists the MOVE declarations only (the
    /// client's KICKOFF_RETURN and PASS_BLOCK states), in the direct list and the oracle alike;
    /// a bomb turn lists no end for a declared bomb catcher (the BOMB state).
    #[test]
    fn a_kick_off_return_and_a_pass_block_declare_moves_only() {
        let mut pos = two_players();
        for mode in [crate::enums::TurnMode::KickoffReturn, crate::enums::TurnMode::PassBlock] {
            pos.g.turn_mode = mode;
            let (m, ctx) = at(StepId::InitSelecting, pos);
            for list in [listed(&m, &ctx), oracle_list(&m, &ctx)] {
                let acts: Vec<_> = list.iter().filter(|a| matches!(a.kind, act::ACTIVATE | act::ACTIVATE_BLOCK | act::ACTIVATE_WITH_TARGET | act::ACTIVATE_SKILL_MOVE)).collect();
                assert!(!acts.is_empty(), "{mode:?}");
                assert!(acts.iter().all(|a| a.kind == act::ACTIVATE && a.b == PlayerAction::Move as i16), "{mode:?} {acts:?}");
            }
            // What the probe counts as the agent's off-dialog answers.
            assert!(client_never_sends(&pos, &Action::new(act::ACTIVATE, 0, PlayerAction::Blitz as i16)));
            assert!(!client_never_sends(&pos, &Action::new(act::ACTIVATE, 0, PlayerAction::Move as i16)));
        }
        pos.g.turn_mode = crate::enums::TurnMode::Regular;
        assert!(!client_never_sends(&pos, &Action::new(act::ACTIVATE, 0, PlayerAction::Blitz as i16)));
        // A hand-off by a HAND_OVER_MOVE player without the ball: never sent by the client.
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::HandOverMove);
        pos.g.ball = Coord::new(3, 3);
        assert!(client_never_sends(&pos, &Action::new(act::HAND_OFF, 1, 0)));
        pos.g.turn_mode = crate::enums::TurnMode::BombHome;
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::ThrowBomb);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        for list in [listed(&m, &ctx), oracle_list(&m, &ctx)] {
            assert!(list.iter().all(|a| !matches!(a.kind, act::END_TURN | act::END_PLAYER_ACTION)), "{list:?}");
        }
    }

    /// A declared PASS player holding the ball at StepInitSelecting (the client's PASS state):
    /// a pass to every square (each taken by the step's CLIENT_PASS arm); a PASS_MOVE player, to
    /// his team-mates with tackle zones only; the oracle agrees on the passes.
    #[test]
    fn a_parked_thrower_lists_his_passes() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let mut pos = two_players();
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Pass);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        let passes = |list: &[Action]| list.iter().filter(|a| a.kind == act::PASS).count();
        let (m, ctx) = at(StepId::InitSelecting, pos);
        assert_eq!(passes(&checked(&m, &ctx, true)), SQUARES);
        assert_eq!(passes(&oracle_list(&m, &ctx)), SQUARES);
        pos.acting.action = Some(PlayerAction::PassMove);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        let list = checked(&m, &ctx, true);
        assert_eq!(passes(&list), 1, "{list:?}");
        assert!(list.contains(&Action::new(act::PASS, Coord::new(5, 5).pack(), 0)));
        // Without the ball: none.
        pos.acting.action = Some(PlayerAction::Pass);
        pos.g.ball = Coord::new(3, 3);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        assert_eq!(passes(&checked(&m, &ctx, true)), 0);
    }

    /// A declared multiple blocker (the client's SYNCHRONOUS_MULTI_BLOCK state): the target
    /// pairs, the deselect and the end of the turn; no route and no other player's
    /// declaration. The oracle agrees.
    #[test]
    fn a_declared_multiple_blocker_lists_his_targets_and_the_ends_only() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::MultipleBlock);
        pos.players[0].set_skills(skills);
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.board.set_coord(33, Coord::new(11, 8));
        pos.board.set_state(33, PState(STANDING | BIT_ACTIVE));
        pos.players[33] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.board.set_coord(1, Coord::new(5, 5));
        pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::MultipleBlock);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        let list = checked(&m, &ctx, false);
        assert!(list.iter().any(|a| a.kind == act::MULTI_BLOCK), "{list:?}");
        assert!(list.contains(&Action::new(act::END_TURN, 0, 0)));
        assert!(list.iter().all(|a| matches!(a.kind, act::MULTI_BLOCK | act::END_TURN | act::END_PLAYER_ACTION | act::ACTIVATE)), "{list:?}");
        assert!(list.iter().all(|a| a.kind != act::ACTIVATE || a.a == 0), "{list:?}");
    }

    /// The blitz target dialog: the blitzer himself, an opponent next to him, an opponent with a
    /// free square next to it within MA + 1; not one beyond (`canBeBlitzed`).
    #[test]
    fn a_blitz_target_must_be_in_reach() {
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Blitz);
        // Slot 32 at (14, 7), four squares off: in reach (MA 6 + 1).
        assert_eq!(blitz_targets(&pos), 1 | 1 << 32);
        pos.board.set_coord(32, Coord::new(11, 7));
        assert_eq!(blitz_targets(&pos), 1 | 1 << 32, "next to him");
        // Nine squares off with MA 6: the nearest free square next to it is eight away.
        pos.board.set_coord(32, Coord::new(19, 7));
        assert_eq!(blitz_targets(&pos), 1);
        pos.acting.current_move = 0;
        pos.board.set_coord(32, Coord::new(18, 7));
        assert_eq!(blitz_targets(&pos), 1 | 1 << 32, "seven squares to the square next to it");
    }

    /// StepInitPassing of a PASS: every square in range of the thrower and the two ends.
    #[test]
    fn a_pass_lists_the_squares_in_range() {
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Pass);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        let from = Coord::new(10, 7);
        let in_range = (0..SQUARES).filter(|&i| crate::passing::pass_distance(&pos, from, Coord::from_index(i)).is_some()).count();
        let (m, ctx) = at(StepId::InitPassing, pos);
        let list = checked(&m, &ctx, true);
        assert_eq!(list.iter().filter(|a| a.kind == act::PASS).count(), in_range);
        assert!(in_range > 100);
        assert!(list.contains(&Action::new(act::END_TURN, 0, 0)));
    }

    /// (m37 r7, f1_matchups18 black_orc v dark_elf seed 61549) StepInitPassing waiting for the
    /// dump-off's pass: the defending coach answers with a square only, neither end is listed.
    #[test]
    fn the_dump_off_pass_lists_no_end() {
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 32;
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.g.defender_action = Some(PlayerAction::DumpOff);
        pos.g.turn_mode = crate::enums::TurnMode::DumpOff;
        pos.g.ball = Coord::new(11, 7);
        pos.g.ball_in_play = true;
        let (m, ctx) = at(StepId::InitPassing, pos);
        let list = listed(&m, &ctx);
        assert!(list.iter().any(|a| a.kind == act::PASS));
        assert!(!list.iter().any(|a| matches!(a.kind, act::END_TURN | act::END_PLAYER_ACTION)), "{list:?}");
        let mut pos = ctx.pos;
        pos.g.turn_mode = crate::enums::TurnMode::Regular;
        pos.g.defender_action = None;
        pos.acting.action = Some(PlayerAction::Pass);
        pos.g.ball = Coord::new(10, 7);
        let (m, ctx) = at(StepId::InitPassing, pos);
        assert!(listed(&m, &ctx).contains(&Action::new(act::END_TURN, 0, 0)));
    }

    /// StepInitPassing without a thrower: an end whose flag the payload holds already changes
    /// nothing (self-play, amazon v goblin seed 6); the other end is still listed.
    #[test]
    fn a_pass_end_already_flagged_is_not_listed_again() {
        use crate::steps::init_passing::{FLAGS, F_END_TURN};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Pass);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        let mut e = Entry::new(StepId::InitPassing);
        e.p[FLAGS] = F_END_TURN;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let list = checked(&m, &ctx, false);
        assert!(!list.contains(&Action::new(act::END_TURN, 0, 0)));
        assert!(list.contains(&Action::new(act::END_PLAYER_ACTION, 0, 0)));
    }

    /// StepJuggernaut's list is its two answers, the yes only when the step holds what it
    /// plays (the old defender state and the label); the oracle agrees.
    #[test]
    fn the_juggernaut_question_lists_its_answers() {
        use crate::steps::juggernaut::{GOTO_ON_SUCCESS, OLD_DEFENDER_STATE};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Juggernaut);
        pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Blitz);
        let no = Action::new(act::USE_SKILL, 0, SkillId::Juggernaut as i16);
        let yes = Action::new(act::USE_SKILL, 1, SkillId::Juggernaut as i16);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        // (m37) The Block and BlitzBlock sequences give the step its label and InitBlocking the
        // old defender state; an entry without them is impossible (a debug assertion).
        let mut e = Entry::new(StepId::Juggernaut);
        e.p[OLD_DEFENDER_STATE] = 1;
        e.p[GOTO_ON_SUCCESS] = crate::enums::Label::END_BLOCKING as i16;
        let m = Machine::at_decision(Stack::new(), e);
        assert_eq!(listed(&m, &ctx), vec![no, yes]);
    }

    /// (12-30) The block target at InitBlocking: an opponent is listed, a team-mate is not (the
    /// client blocks only an opponent: `BlockLogicExtension.isValidBlitzTarget`), though the step
    /// takes the command (a trial accepts it).
    #[test]
    fn a_block_target_is_an_opponent_only() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        let mut pos = two_players();
        pos.board.set_coord(1, Coord::new(10, 8));
        pos.board.set_state(1, PState(STANDING | BIT_ACTIVE));
        pos.players[1] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let m = Machine::at_decision(Stack::new(), Entry::new(StepId::InitBlocking));
        let blocks: Vec<i16> = checked(&m, &ctx, true).into_iter().filter(|a| a.kind == act::BLOCK).map(|a| a.a).collect();
        assert_eq!(blocks, vec![32]);
        let mut s = Box::new(Scratch::new());
        assert_eq!(trial(&m, &ctx, Action::new(act::BLOCK, 1, 0), &mut s), Trial::Accepted);
    }

    /// A Solid Defence choice: the sets of at most `allowed` players in the Solid Defence mode
    /// only (a larger set or the Charge mode is unported, so it is not tried); a Charge choice:
    /// every set in the Charge mode.
    #[test]
    fn a_kick_off_choice_lists_the_results_sets_only() {
        use crate::steps::kickoff::apply_kickoff_result::{ALLOWED_SHIFT, ELIGIBLE, RESULT, STATE};
        use crate::steps::kickoff::result;
        let mut pos = two_players();
        for (slot, x) in [(1u8, 5i8), (2, 3)] {
            pos.board.set_coord(slot, Coord::new(x, 3));
            pos.board.set_state(slot, pos.board.state(0).unwrap());
            pos.players[slot as usize] = pos.players[0];
        }
        pos.g.turn_mode = crate::enums::TurnMode::Kickoff;
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::ApplyKickoffResult);
        e.p[RESULT] = result::SOLID_DEFENCE as i16;
        e.p[ELIGIBLE] = 0b111;
        e.p[STATE] = 1 << ALLOWED_SHIFT;
        let m = Machine::at_decision(Stack::new(), e);
        let choices: Vec<Action> = checked(&m, &ctx, false).into_iter().filter(|a| a.kind == act::KICKOFF_CHOICE).collect();
        assert!(choices.iter().all(|a| a.b == 0 && a.path.len() <= 1), "{choices:?}");
        assert_eq!(choices.iter().filter(|a| a.path.len() == 1).count(), 3);
        let mut s = Box::new(Scratch::new());
        let two = Action { path: crate::steps::pick_me_up::selection(&[0, 1]).unwrap(), ..Action::new(act::KICKOFF_CHOICE, 0, 0) };
        assert_eq!(trial(&m, &ctx, two, &mut s), Trial::Unported);
        e.p[RESULT] = result::CHARGE as i16;
        let m = Machine::at_decision(Stack::new(), e);
        let choices: Vec<Action> = checked(&m, &ctx, false).into_iter().filter(|a| a.kind == act::KICKOFF_CHOICE).collect();
        assert!(choices.iter().all(|a| a.b == 1), "{choices:?}");
        assert!(choices.iter().any(|a| a.path.len() == 3));
    }

    /// StepApplyKickoffResult (StepApplyKickoffResult.java `handleCommand`, the Charge's
    /// `playerIdsSelected`): the server takes any set of the eligible players (the d3+3 limit is
    /// the client's). With all eleven players of the kicking team free, that is 2^11 sets, which
    /// fit the list (m37 bias self-play: orc v skaven seeds 971471 and 971503, dwarf v human
    /// 970522 overflowed at 1,024).
    #[test]
    fn a_charge_of_eleven_free_players_lists_every_set() {
        use crate::steps::kickoff::apply_kickoff_result::{ALLOWED_SHIFT, ELIGIBLE, RESULT, STATE};
        use crate::steps::kickoff::result;
        let mut pos = two_players();
        for slot in 1u8..11 {
            pos.board.set_coord(slot, Coord::new(2 + slot as i8, 1 + (slot % 3) as i8 * 4));
            pos.board.set_state(slot, pos.board.state(0).unwrap());
            pos.players[slot as usize] = pos.players[0];
        }
        pos.g.turn_mode = crate::enums::TurnMode::Kickoff;
        let ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::ApplyKickoffResult);
        e.p[RESULT] = result::CHARGE as i16;
        e.p[ELIGIBLE] = 0x7ff;
        e.p[STATE] = 4 << ALLOWED_SHIFT;
        let m = Machine::at_decision(Stack::new(), e);
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        let choices: Vec<Action> = checked(&m, &ctx, false).into_iter().filter(|a| a.kind == act::KICKOFF_CHOICE).collect();
        assert_eq!(choices.len(), 2048);
        assert!(choices.iter().all(|a| a.b == 1), "{choices:?}");
        assert!(choices.iter().any(|a| a.path.len() == 11));
    }

    /// The Saboteur question of StepDropFallingPlayers (a falling attacker with Saboteur in a
    /// block): no and yes for the skill, the same list as the trials'.
    #[test]
    fn the_saboteur_question_lists_its_answers() {
        use crate::machine::{Fx, Param};
        use crate::pstate::{PState, BIT_ACTIVE, FALLING, STANDING};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Saboteur);
        pos.players[0].set_skills(skills);
        pos.board.set_state(0, PState(FALLING | BIT_ACTIVE));
        pos.board.set_coord(32, Coord::new(11, 7));
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = 32;
        let mut ctx = Ctx { pos, dice: SeededDice::new(7), path: crate::geom::Path::EMPTY };
        let mut e = Entry::new(StepId::DropFallingPlayers);
        crate::steps::drop_falling_players::set_param(&mut e, &Param { key: crate::enums::ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::drop_falling_players::start(&mut ctx, &mut e, &mut fx), crate::machine::Flow::Continue);
        let m = Machine::at_decision(Stack::new(), e);
        let no = Action::new(act::USE_SKILL, 0, SkillId::Saboteur as i16);
        let yes = Action::new(act::USE_SKILL, 1, SkillId::Saboteur as i16);
        assert_eq!(checked(&m, &ctx, false), vec![no, yes]);
        // (m37 r17) The attacker said yes and his roll failed: every pass rolls again, so the
        // direct arm gives way to the trial list (m37s_r17e_skill_dir lacked 56 codes there).
        let mut e = *m.current().unwrap();
        assert!(!crate::steps::drop_falling_players::rerun_rolls(&ctx.pos, &e));
        e.p[crate::steps::drop_falling_players::SABOTEUR] |= 2 << crate::steps::drop_falling_players::S_USING_ATTACKER;
        assert!(crate::steps::drop_falling_players::rerun_rolls(&ctx.pos, &e));
        let m = Machine::at_decision(Stack::new(), e);
        let list = checked(&m, &ctx, false);
        assert!(list.len() > 2, "{list:?}");
    }

    #[test]
    fn a_player_set_code_round_trips_in_slot_order() {
        let buf = LegalBuf::new();
        let mut a = Action::new(act::PICK_ME_UP, 0, 0);
        a.path = crate::steps::pick_me_up::selection(&[39, 33, 36]).unwrap();
        let c = encode(&a).unwrap();
        let d = decode(c, &buf);
        let slots: Vec<i8> = d.path.as_slice().iter().map(|c| c.x).collect();
        assert_eq!(slots, vec![33, 36, 39]);
        // Two teams in one list: not encodable.
        a.path = crate::steps::pick_me_up::selection(&[1, 33]).unwrap();
        assert_eq!(encode(&a), None);
    }

    /// The forms of a set that names a slot past the 20th (12-27): the high form (all in slots
    /// 12..32), the sparse form (up to four players anywhere), none past that. A set of the
    /// first 20 slots keeps its old code (the low form, bits 21 and 22 clear).
    #[test]
    fn a_player_set_past_the_twentieth_slot_has_a_high_or_sparse_code() {
        let buf = LegalBuf::new();
        let round = |slots: &[u8], b: i16| -> Option<(Code, Vec<i8>, i16)> {
            let mut a = Action::new(act::KICKOFF_CHOICE, 0, b);
            a.path = crate::steps::pick_me_up::selection(slots).unwrap();
            let c = encode(&a)?;
            let d = decode(c, &buf);
            assert_eq!(encode(&d), Some(c));
            Some((c, d.path.as_slice().iter().map(|c| c.x).collect(), d.b))
        };
        // Low form: the code of before (team bit, b in bit 20, the mask).
        let (c, s, b) = round(&[33, 39, 51], 1).unwrap();
        assert_eq!(c, (act::KICKOFF_CHOICE as u32) << 24 | 1 << 23 | 1 << 20 | 1 << 1 | 1 << 7 | 1 << 19);
        assert_eq!((s, b), (vec![33, 39, 51], 1));
        assert_eq!(c & (PLAYERS_HIGH | PLAYERS_SPARSE), 0);
        // High form: slots 12..32 of a team, any number.
        let (c, s, _) = round(&[44, 52, 63, 58, 50, 47], 0).unwrap();
        assert_ne!(c & PLAYERS_HIGH, 0);
        assert_eq!(s, vec![44, 47, 50, 52, 58, 63]);
        // Sparse form: up to four players across slot 12 and slot 20.
        for set in [&[3u8, 25][..], &[0, 31], &[1, 2, 30], &[0, 5, 11, 20], &[20]] {
            let (c, s, b) = round(set, 1).unwrap();
            if set.iter().all(|&x| x as usize >= HIGH_BASE) {
                assert_ne!(c & PLAYERS_HIGH, 0, "{set:?}");
            } else {
                assert_ne!(c & PLAYERS_SPARSE, 0, "{set:?}");
            }
            let mut want: Vec<i8> = set.iter().map(|&x| x as i8).collect();
            want.sort();
            assert_eq!((s, b), (want, 1));
        }
        // Five or more players across both ends: no code.
        assert_eq!(round(&[0, 1, 2, 3, 20], 0), None);
        // The b field holds 0 and 1 only.
        assert_eq!(round(&[1], 2), None);
    }

    /// The kinds of the 12-26 merge: the foul at StepInitMoving, the inducement answers, the
    /// wizard's spell on a square (its own form: the packed square does not fit 12 bits), the
    /// prayer choice with nobody; the purchase (a list in the path) has no code.
    #[test]
    fn the_merged_kinds_round_trip() {
        use crate::steps::init_inducement::ty;
        let buf = LegalBuf::new();
        for a in [
            Action::new(act::FOUL, 40, 0),
            Action::new(act::USE_INDUCEMENT, ty::PLAGUE_DOCTOR, 0),
            Action::new(act::ACKNOWLEDGE, 0, 0),
            Action::new(act::SELECT_WEATHER, 4, 0),
            Action::new(act::WIZARD_SPELL, 2, Coord::new(25, 14).pack()),
            Action::new(act::WIZARD_SPELL, 0, Coord::new(0, 0).pack()),
            Action::new(act::PRAYER_CHOICE, crate::steps::NO_PLAYER, 2),
            Action::new(act::PRAYER_CHOICE, 63, 0),
            Action::new(act::SELECT_SKILL, SkillId::COUNT as i16 - 1, 0),
            Action::new(act::BUY_NOTHING, 0, 1),
        ] {
            let c = encode(&a).expect("encodable");
            assert_eq!(decode(c, &buf), a, "{a:?}");
        }
        assert_eq!(encode(&Action::new(act::BUY_INDUCEMENTS, 0, 1)), None);
        assert_eq!(encode(&Action::new(act::WIZARD_SPELL, 1, Coord::NONE.pack())), None);
    }

    /// StepWeatherMage: with the sum not known the acknowledgement and every weather, all
    /// accepted; with the sum, the dialog's answers only (the weathers of sum ±2, or the
    /// acknowledgement of a single option).
    #[test]
    fn a_weather_mage_lists_every_weather_and_the_acknowledgement() {
        use crate::enums::Weather;
        use crate::steps::weather_mage::SUM;
        let (m, ctx) = at(StepId::WeatherMage, two_players());
        let list = checked(&m, &ctx, true);
        assert!(list.contains(&Action::new(act::ACKNOWLEDGE, 0, 0)));
        assert_eq!(list.iter().filter(|a| a.kind == act::SELECT_WEATHER).count(), Weather::COUNT);
        let mut e = Entry::new(StepId::WeatherMage);
        e.p[SUM] = 2;
        let list = checked(&Machine::at_decision(Stack::new(), e), &ctx, true);
        let want: Vec<Action> = [Weather::Nice, Weather::VerySunny, Weather::SwelteringHeat]
            .iter()
            .map(|&w| Action::new(act::SELECT_WEATHER, w as i16, 0))
            .collect();
        assert_eq!(list.len(), 3, "{list:?}");
        assert!(want.iter().all(|a| list.contains(a)), "{list:?}");
        e.p[SUM] = 7;
        let list = checked(&Machine::at_decision(Stack::new(), e), &ctx, true);
        assert_eq!(list, vec![Action::new(act::ACKNOWLEDGE, 0, 0)]);
    }

    /// StepInitInducement in a phase: the acknowledgement and the inducement types the step
    /// takes; outside a phase every answer goes on.
    #[test]
    fn an_inducement_window_lists_the_types_and_the_acknowledgement() {
        use crate::steps::init_inducement::{ty, PHASE};
        let mut e = Entry::new(StepId::InitInducement);
        e.p[PHASE] = 1;
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos: two_players(), dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let list = listed(&m, &ctx);
        assert!(list.contains(&Action::new(act::ACKNOWLEDGE, 0, 0)));
        assert!(list.contains(&Action::new(act::USE_INDUCEMENT, ty::OTHER, 0)));
        assert!(list.iter().all(|a| matches!(a.kind, act::ACKNOWLEDGE | act::USE_INDUCEMENT)));
    }

    /// The Kick question after the scatter roll: no and yes for the kicker's Kick.
    #[test]
    fn the_kick_question_lists_no_and_yes_for_the_kickers_skill() {
        use crate::props::PropSet;
        use crate::steps::kickoff::scatter_roll_ask_after::{DIRECTION, DISTANCE, KICKER, PH_START, START};
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Kick);
        pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
        let mut e = Entry::new(StepId::KickoffScatterRollAskAfter);
        e.phase |= PH_START;
        e.p[START] = Coord::new(20, 7).pack();
        e.p[DIRECTION] = 3;
        e.p[DISTANCE] = 4;
        e.p[KICKER] = crate::steps::sq_word(Coord::new(10, 7));
        let m = Machine::at_decision(Stack::new(), e);
        let ctx = Ctx { pos, dice: SeededDice::new(3), path: crate::geom::Path::EMPTY };
        let list = listed(&m, &ctx);
        assert_eq!(list, vec![Action::new(act::USE_SKILL, 0, SkillId::Kick as i16), Action::new(act::USE_SKILL, 1, SkillId::Kick as i16)]);
        // Without a kicker on the square: nothing to ask.
        let mut ctx = ctx;
        ctx.pos.board.set_coord(0, Coord::new(9, 7));
        assert!(listed(&m, &ctx).is_empty());
    }

    /// StepInitMoving of a FOUL_MOVE player: the foul of a downed opponent next to him, not of
    /// a standing one or one further away; none once he has fouled.
    #[test]
    fn a_foul_move_player_lists_the_foul_of_a_downed_neighbour() {
        use crate::pstate::{PState, PRONE, STANDING};
        let mut pos = two_players();
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::FoulMove);
        for (slot, x, st) in [(33u8, 11i8, PRONE), (34, 9, STANDING), (35, 13, PRONE)] {
            pos.board.set_coord(slot, Coord::new(x, 7));
            pos.board.set_state(slot, PState(st));
        }
        let (m, ctx) = at(StepId::InitMoving, pos);
        let fouls: Vec<i16> = listed(&m, &ctx).iter().filter(|a| a.kind == act::FOUL).map(|a| a.a).collect();
        assert_eq!(fouls, vec![33]);
        let mut ctx = ctx;
        ctx.pos.acting.set_flag(crate::state::ap::HAS_FOULED, true);
        assert!(!listed(&m, &ctx).iter().any(|a| a.kind == act::FOUL));
    }

    /// (m39 f17_cov_rare) A Bombardier's bomb declaration with nobody acting: listed when he is
    /// not the bombardier yet (it names him and waits for the throw), and when he is the
    /// bombardier already only as its trial answers (both engines refused 15 such declarations
    /// that the list gave as taken).
    #[test]
    fn a_bombardier_who_is_the_bombardier_already_lists_the_bomb_by_its_trial() {
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Bombardier);
        pos.players[0].set_skills(skills);
        let bomb = Action::new(act::ACTIVATE, 0, PlayerAction::ThrowBomb as i16);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        assert!(listed(&m, &ctx).contains(&bomb));
        let mut ctx = ctx;
        ctx.pos.g.original_bombardier = 0;
        let sound = on_big_stack(|| {
            let mut s = Box::new(Scratch::new());
            trial(&m, &ctx, bomb, &mut s) == Trial::Accepted
        });
        assert_eq!(listed(&m, &ctx).contains(&bomb), sound);
    }

    /// `Game::legal` and `Game::apply_code`: the list of a game is the list of its parts; a
    /// listed code applied on a seed is the decoded action applied on that seed; a game that
    /// is not at a decision lists nothing.
    #[test]
    fn a_game_lists_and_applies_its_codes() {
        use crate::game::Game;
        let mut stack = Stack::new();
        assert!(stack.push(Entry::new(StepId::EndTurn)));
        let g: Game = Game::at_decision(two_players(), stack, Entry::new(StepId::InitSelecting), crate::geom::Path::EMPTY, SeededDice::new(1));
        let mut buf = Box::new(LegalBuf::new());
        let mut other = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(g.legal(&mut buf, &mut s), Status::Listed);
        assert_eq!(legal(g.machine(), g.ctx(), &mut other, &mut s), Status::Listed);
        assert_eq!(buf.as_slice(), other.as_slice());
        let code = encode(&Action::new(act::ACTIVATE, 0, PlayerAction::Move as i16)).unwrap();
        assert!(buf.as_slice().contains(&code));
        let mut fx = Box::new(Fx::new());
        let mut a = g.clone();
        let mut b = g.clone();
        let sa = a.apply_code(code, &buf, 9, &mut fx);
        let sb = b.apply_seeded(decode(code, &buf), 9, &mut fx);
        assert_eq!(sa, sb);
        assert!(sa.is_decision());
        assert_eq!(a.hash(), b.hash());
        // The declared mover's list holds his moves (applied in a whole game: the bridge's
        // `legal_selfplay` tests; this bare stack holds no move sequence).
        assert_eq!(a.legal(&mut buf, &mut s), Status::Listed);
        assert!(buf.as_slice().iter().any(|&c| kind_of(c) == act::MOVE));
        // Not at a decision: nothing.
        let (mut done, _) = Game::<SeededDice>::start(two_players(), Stack::new(), SeededDice::new(1), &mut fx);
        assert_eq!(done.legal(&mut buf, &mut s), Status::NoDecision);
        assert_eq!(buf.n, 0);
        done.parts_mut().1.pos.g.status = crate::enums::GameStatus::Finished;
        assert_eq!(done.legal(&mut buf, &mut s), Status::NoDecision);
    }

    /// Round 5: the 12-26 merge's kinds round trip (the multiple block's pair in the wide
    /// form, the Furious Outburst square in the square form, the small forms).
    #[test]
    fn the_round5_kinds_round_trip() {
        use crate::steps::multi_block::{pair_of, STAB};
        let buf = LegalBuf::new();
        for a in [
            Action::new(act::MULTI_BLOCK, pair_of(32, 34), 0),
            Action::new(act::MULTI_BLOCK, pair_of(63, 0) | STAB, 0),
            Action::new(act::MULTI_BLOCK, pair_of(5, NO_SLOT), 0),
            Action::new(act::FURIOUS_OUTBURST_SQUARE, Coord::new(25, 14).pack(), 0),
            Action::new(act::BLOCK_CHOICE_FOR_TARGET, 2, 40),
            Action::new(act::RE_ROLL_FOR_TARGET, crate::steps::multi_block::re_rolled::FOUL_APPEARANCE + 1, 0),
            Action::new(act::KICKOFF_RESULT_CHOICE, crate::steps::kickoff::result::PITCH_INVASION as i16, 0),
        ] {
            let c = encode(&a).expect("encodable");
            assert_eq!(decode(c, &buf), a, "{a:?}");
            assert_eq!(kind_of(c), a.kind);
        }
        assert_eq!(encode(&Action::new(act::MULTI_BLOCK, -1, 0)), None);
        assert_eq!(encode(&Action::new(act::MULTI_BLOCK, 3, 1)), None);
    }

    /// The overtime kick-off result choice (StepKickoffResultRoll) lists the eleven results;
    /// the penalty shoot-out (StepPenaltyShootout) the acknowledgement.
    #[test]
    fn the_overtime_choices_list_their_answers() {
        use crate::steps::kickoff::result;
        let (m, ctx) = at(StepId::KickoffResultRoll, two_players());
        let got: Vec<i16> = checked(&m, &ctx, false).iter().map(|a| {
            assert_eq!(a.kind, act::KICKOFF_RESULT_CHOICE);
            a.a
        }).collect();
        let want: Vec<i16> = (result::GET_THE_REF..=result::PITCH_INVASION).map(|r| r as i16).collect();
        assert_eq!(got, want);
        let (m, ctx) = at(StepId::PenaltyShootout, two_players());
        assert_eq!(checked(&m, &ctx, false), vec![Action::new(act::ACKNOWLEDGE, 0, 0)]);
    }

    /// A player who declared MULTIPLE_BLOCK lists his target pairs: each opponent next to him
    /// alone and each ordered pair of them (no STAB without the skill); a player who is not
    /// standing next to him is no target.
    #[test]
    fn a_multiple_blocker_lists_his_target_pairs() {
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
        use crate::steps::multi_block::pair_of;
        let mut pos = two_players();
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::MultipleBlock);
        pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 4, 9], skills, PropSet::EMPTY);
        for (slot, c, st) in [(33u8, Coord::new(11, 7), STANDING), (34, Coord::new(11, 8), STANDING), (35, Coord::new(9, 7), PRONE)] {
            pos.board.set_coord(slot, c);
            pos.board.set_state(slot, PState(st | BIT_ACTIVE));
            pos.players[slot as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        }
        pos.acting.slot = 0;
        pos.acting.action = Some(PlayerAction::MultipleBlock);
        let (m, ctx) = at(StepId::InitSelecting, pos);
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(legal(&m, &ctx, &mut buf, &mut s), Status::Listed);
        let mut pairs: Vec<i16> = buf.as_slice().iter().filter(|&&c| kind_of(c) == act::MULTI_BLOCK).map(|&c| decode(c, &buf).a).collect();
        pairs.sort_unstable();
        let mut want = vec![pair_of(33, NO_SLOT), pair_of(34, NO_SLOT), pair_of(33, 34), pair_of(34, 33)];
        want.sort_unstable();
        assert_eq!(pairs, want);
    }
}
