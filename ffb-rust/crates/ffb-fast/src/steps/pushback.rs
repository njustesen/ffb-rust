//! bb2025 `StepPushback`: `ffb-engine/src/step/bb2025/block/step_pushback.rs`, with
//! `UtilServerPushback` (`util/util_server_pushback.rs`) and the conditions of its six hooks
//! (`skill_behaviour/bb2025/{take_root,stand_firm,grab,sidestep,monstrous_mouth,eye_gouge}_
//! behaviour.rs`).
//!
//! Ported: the first push of the block's defender to a free square. `start` finds the three
//! squares behind the defender and waits for the coach when one of them is free and no hook
//! acts; the push command moves the defender (a ball at rest on his square goes along) and
//! publishes DEFENDER_PUSHED, STARTING_PUSHBACK_SQUARE (none), for a push onto a moving ball
//! CATCH_SCATTER_THROW_IN_MODE (scatter) and PUSHED_ON_BALL, then PLAYER_ENTERING_SQUARE and
//! PLAYER_WAS_PUSHED.
//!
//! The chain push: with the three squares on the pitch and occupied the step waits; the push
//! command onto one of them goes on the engine's stack of pushes (`pushback_stack`), makes it
//! the starting square (selected, locked), and the step runs again for the player standing
//! there (the hooks run for him as for the defender, with his present state for the tackle
//! zones). A push of the last player to a free square, or into the crowd, ends the chain: the
//! stack is emptied last push first, each player onto the square the one before him left, with
//! the parameters of each push. A Stand Firm, a rooted or a chomped player in the chain empties
//! the stack and nobody moves. The engine keeps that stack outside its JSON; this step keeps it
//! in [`CHAIN`] (the game's defender, then the direction of each chosen square), and the bridge
//! finds it from the position when it enters inside a chain ([`chains_full`]).
//!
//! Unported:
//! - (m37 r12: `start` without a starting square waits as the engine does, and a missing old
//!   defender state counts as having tackle zones, as in the engine);
//! - (m37 r14: a player on the starting square who is not the game's defender is the one
//!   pushed, as in the engine; a chain longer than [`CHAIN_MAX`] and answer maps of more than
//!   two players are held in the step's continuation entries, [`Held`]);
//! - a push into the crowd with an injury that is not held (`injury::handle_crowd_push`, a
//!   bb2016 card property, class c);
//! - a push onto an occupied square that was not offered (class d);
//! - an attacker who has Grab or Eye Gouge without the skill's properties (or the properties
//!   without the skill; class a).
//!
//! Eye Gouge (priority 3) sets the eye-gouged bit of the game's defender whenever the hooks
//! reach it for him. Grab (priority 5; [`grab_applies`]) cancels the defender's Side Step and
//! gives the attacker the free squares around the pushed player: at once when the regular
//! squares are all free, else after the Grab question (`act::USE_SKILL`); declined, the answer
//! is kept and the regular push (or the crowd) follows.
//!
//! The push into the crowd of the pushed player (no square behind him, after the hooks): see
//! [`crowd_push`].
//!
//! A rooted pushed player (the Take Root hook) or a chomped one (the Monstrous Mouth hook) is
//! not pushed: the hook publishes FOLLOWUP_CHOICE (no), BALL_KNOCKED_LOOSE (no) and the cleared
//! catch mode, and the other hooks do not run.
//!
//! Not carried: the pushback squares of the field model. The engine marks the chosen one and
//! clears them all when the push is made; nothing else reads them on the ported path. The
//! command needs none of the hook conditions: with a push on the stack and a free square the
//! engine pushes at once.
//!
//! Payload: the old defender state (`PlayerState` id) and the starting square as one word
//! ([`square_word`], 0 = none), the two answer maps ([`answer_word`]), `grabbing`, and the
//! stack of pushes ([`CHAIN`], not in the engine's JSON).

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::steps::init_feeding::SCATTER_BALL;
use crate::geom::{Coord, Dir};
use crate::injury::handle_crowd_push;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, Position};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// [`square_word`], 0 = none.
pub const STARTING_SQUARE: usize = 1;

/// `side_stepping`: [`answer_word`].
pub const SIDE_STEP: usize = 2;
/// `standing_firm`: [`answer_word`].
pub const STAND_FIRM: usize = 3;

/// `grabbing`: unset 0, false 1, true 2 (true only between the answer and the hooks, which
/// take it back).
pub const GRAB: usize = 4;

/// The engine's stack of pushes (`pushback_stack`, not in its JSON): bits 0-2 the number of
/// pushes on it (0 to [`CHAIN_MAX`]), then three bits a push, the first lowest: the direction
/// (`Dir`) of the square it chose from the square of the player it pushes. The first push
/// moves the game's defender; each later one the player standing on the square the push before
/// chose (nobody moves until the stack is emptied). 0 = empty.
pub const CHAIN: usize = 5;
/// The most pushes [`CHAIN`] holds.
pub const CHAIN_MAX: usize = 4;

/// (m37 r14) The most pushes a chain holds: [`CHAIN`] the first [`CHAIN_MAX`], the step's chain
/// continuation ([`CONT_CHAIN`]) the rest. A chain moves each player once (a square chosen
/// among three occupied ones, nobody moving before the chain ends) and never the attacker:
/// at most the 21 other players on the pitch.
pub const CHAIN_CAP: usize = 23;

/// (m37 r14) `Entry::phase` of the step's continuation entry (`stack::F_CONT`) that holds what
/// [`CHAIN`] does not: the root square (word [`C_ROOT`]: `Coord::index` + 1 of the square of
/// the chain's first pushed player when that is not the game's defender's square, as in a
/// multiple block whose other target's chain pushed someone onto it; 0 = the defender's), the
/// number of pushes past [`CHAIN_MAX`] ([`C_MORE`]) and their directions, five a word from
/// [`C_DIRS`] (three bits each, the first lowest).
pub const CONT_CHAIN: u8 = 1;
/// (m37 r14) `Entry::phase` of the continuation entry that holds the answers the two answer
/// words have no room for: by chain position (0 the root player, `i` the player the `i`-th
/// push reached), four bits a position, four positions a word (the lowest first): bits 0-1
/// `usingStandFirm`, bits 2-3 `usingSideStep` (0 none, 1 false, 2 true). Each answer is the
/// one of the player at its position, so the map is whole: [`answer`].
pub const CONT_ANSWERS: u8 = 2;
pub const C_ROOT: usize = 0;
pub const C_MORE: usize = 1;
pub const C_DIRS: usize = 2;

/// (m37 r14) The step's continuation entries ([`CONT_CHAIN`], [`CONT_ANSWERS`]), taken from the
/// machine (`Fx::conts`) when the step runs and given back ([`Held::put`]) when it ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Held {
    pub chain: Option<Entry>,
    pub answers: Option<Entry>,
}

impl Held {
    pub const NONE: Held = Held { chain: None, answers: None };

    /// The Pushback continuation entries among `conts`.
    pub fn of(conts: &[Entry]) -> Held {
        let mut h = Held::NONE;
        for c in conts {
            if c.step != crate::enums::StepId::Pushback {
                continue;
            }
            match c.phase {
                CONT_CHAIN => h.chain = Some(*c),
                CONT_ANSWERS => h.answers = Some(*c),
                _ => {}
            }
        }
        h
    }

    /// The continuation entries on top of a stack whose current step is a Pushback (`legal`).
    pub fn of_stack(stack: &crate::stack::Stack) -> Held {
        let es = stack.entries();
        let n = es.iter().rev().take_while(|t| t.flags & crate::stack::F_CONT != 0).count();
        Held::of(&es[es.len() - n..])
    }

    /// The entries, in the order the machine keeps them.
    pub fn entries(&self) -> ([Entry; 2], usize) {
        let mut out = [Entry::new(crate::enums::StepId::Pushback); 2];
        let mut n = 0;
        for c in [self.chain, self.answers].into_iter().flatten() {
            out[n] = c;
            n += 1;
        }
        (out, n)
    }

    /// Gives the entries to the machine.
    pub fn put(&self, fx: &mut Fx) {
        let (es, n) = self.entries();
        fx.set_conts(&es[..n]);
    }

    fn cont(phase: u8) -> Entry {
        let mut e = Entry::new(crate::enums::StepId::Pushback);
        e.flags = crate::stack::F_CONT;
        e.phase = phase;
        e
    }
}

/// (m37 r14) A whole stack of pushes: the directions, first first (for the bridge, which finds
/// it from the position, [`chains_full`], and loads it, [`load_chain`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chain {
    pub n: u8,
    pub dirs: [u8; CHAIN_CAP],
}

impl Chain {
    pub const EMPTY: Chain = Chain { n: 0, dirs: [0; CHAIN_CAP] };

    fn with(mut self, dir: Dir) -> Chain {
        self.dirs[self.n as usize] = dir as u8;
        self.n += 1;
        self
    }
}

/// The number of pushes on the stack.
pub fn chain_count(e: &Entry, h: &Held) -> usize {
    chain_len(e.p[CHAIN]) + h.chain.map_or(0, |c| c.p[C_MORE] as usize)
}

/// The direction of push `i` (below [`chain_count`]).
pub fn chain_dir_at(e: &Entry, h: &Held, i: usize) -> Dir {
    if i < CHAIN_MAX {
        return chain_dir(e.p[CHAIN], i);
    }
    let j = i - CHAIN_MAX;
    let w = h.chain.map_or(0, |c| c.p[C_DIRS + j / 5]);
    DIRS[((w >> (3 * (j % 5))) & 7) as usize]
}

/// The stack of pushes as a [`Chain`].
pub fn chain_of(e: &Entry, h: &Held) -> Chain {
    let mut c = Chain::EMPTY;
    for i in 0..chain_count(e, h).min(CHAIN_CAP) {
        c = c.with(chain_dir_at(e, h, i));
    }
    c
}

/// One more push in `dir`; `false` when the stack holds [`CHAIN_CAP`].
fn chain_append(e: &mut Entry, h: &mut Held, dir: Dir) -> bool {
    let k = chain_count(e, h);
    if k < CHAIN_MAX {
        if let Some(w) = chain_with(e.p[CHAIN], dir) {
            e.p[CHAIN] = w;
            return true;
        }
        return false;
    }
    if k >= CHAIN_CAP {
        return false;
    }
    let c = h.chain.get_or_insert(Held::cont(CONT_CHAIN));
    let j = k - CHAIN_MAX;
    c.p[C_DIRS + j / 5] |= (dir as i16) << (3 * (j % 5));
    c.p[C_MORE] += 1;
    true
}

/// The stack of pushes emptied (the root goes with it: the step ends).
fn chain_clear(e: &mut Entry, h: &mut Held) {
    e.p[CHAIN] = 0;
    h.chain = None;
}

/// Writes a whole stack of pushes into the entry and its continuation (for the bridge).
pub fn load_chain(e: &mut Entry, h: &mut Held, c: &Chain) -> bool {
    let root = h.chain.map_or(0, |x| x.p[C_ROOT]);
    e.p[CHAIN] = 0;
    h.chain = None;
    for i in 0..c.n as usize {
        if !chain_append(e, h, DIRS[c.dirs[i] as usize & 7]) {
            return false;
        }
    }
    if root != 0 {
        h.chain.get_or_insert(Held::cont(CONT_CHAIN)).p[C_ROOT] = root;
    }
    true
}

/// The square of the chain's first pushed player: the game's defender's, or the one
/// [`CONT_CHAIN`] holds.
fn root_square(pos: &Position, h: &Held) -> Coord {
    match h.chain.map_or(0, |c| c.p[C_ROOT]) {
        0 => {
            let d = pos.g.defender;
            if d == NO_SLOT {
                Coord::NONE
            } else {
                pos.board.coord(d)
            }
        }
        w => Coord::from_index((w - 1) as usize),
    }
}

/// Keeps `square` (the starting square of an empty stack, about to change) as the root when it
/// is not the game's defender's square.
fn hold_root(pos: &Position, h: &mut Held, square: Coord) {
    let d = pos.g.defender;
    if d != NO_SLOT && pos.board.coord(d) == square {
        return;
    }
    // (m37 r19, class a) Unreachable in bb2025: every starting square is the defender's square
    // when his push starts. StepBlockChoice (step/bb2025/block/step_block_choice.rs:224-261)
    // and the dodge and Juggernaut paths publish STARTING_PUSHBACK_SQUARE from
    // `util_block_sequence::init_pushback` (step/action/block/util_block_sequence.rs:22-31):
    // `find_starting_square(attacker, defender's CURRENT coordinate)`, whose square is that
    // coordinate (util/util_server_pushback.rs:42). In a multiple block each target's
    // evaluation sequence (SetDefender, BlockChoice, .., Pushback, ConsumeParameter:
    // mutliblock/step_block_roll_multiple.rs:51-83) runs after the earlier target's pushes, so
    // a target the other chain moved starts from where he stands (m37s_r19_root: the six root
    // games, the scene's dice chosen to push, no root reached). Two players on one
    // square (a shadower) share the defender's square, which returns above.
    debug_assert!(false, "Pushback: a starting square that is not the defender's");
    h.chain.get_or_insert(Held::cont(CONT_CHAIN)).p[C_ROOT] = square.index() as i16 + 1;
}

/// The answer the map `map` ([`STAND_FIRM`] or [`SIDE_STEP`]) holds for `player`, who stands at
/// chain position `at`: from the map's word, else from [`CONT_ANSWERS`].
pub fn answer(e: &Entry, h: &Held, map: usize, player: Slot, at: usize) -> Option<bool> {
    answer_of(e.p[map], player).or_else(|| {
        let c = h.answers?;
        if at > CHAIN_CAP {
            return None;
        }
        let shift = 4 * (at % 4) + if map == SIDE_STEP { 2 } else { 0 };
        match (c.p[at / 4] as u16 >> shift) & 3 {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    })
}

/// `player`'s answer (at chain position `at`) put in the map `map`: into its word while it has
/// room, else into [`CONT_ANSWERS`].
pub fn set_answer(e: &mut Entry, h: &mut Held, map: usize, player: Slot, at: usize, yes: bool) -> bool {
    if let Some(w) = answer_set(e.p[map], player, yes) {
        e.p[map] = w;
        return true;
    }
    if at > CHAIN_CAP {
        return false;
    }
    let c = h.answers.get_or_insert(Held::cont(CONT_ANSWERS));
    let shift = 4 * (at % 4) + if map == SIDE_STEP { 2 } else { 0 };
    let w = (c.p[at / 4] as u16 & !(3 << shift)) | ((1 + yes as u16) << shift);
    c.p[at / 4] = w as i16;
    true
}

/// (m37 r14) The answers of a map loaded whole (the bridge: the engine's `HashMap`): the two
/// players at the lowest chain positions into the word, the others into [`CONT_ANSWERS`], as the
/// step files them (in the order the chain reaches the players). `positions[i]`: the chain
/// position of `entries[i].0`. `false` when two players share a position.
pub fn load_answers(e: &mut Entry, h: &mut Held, map: usize, entries: &[(Slot, bool)], positions: &[usize]) -> bool {
    e.p[map] = 0;
    let mut order = [0usize; CHAIN_CAP + 1];
    let n = entries.len().min(CHAIN_CAP + 1);
    for (i, o) in order.iter_mut().enumerate().take(n) {
        *o = i;
    }
    order[..n].sort_by_key(|i| positions[*i]);
    for w in order[..n].windows(2) {
        if positions[w[0]] == positions[w[1]] {
            return false;
        }
    }
    for &i in &order[..n] {
        if !set_answer(e, h, map, entries[i].0, positions[i], entries[i].1) {
            return false;
        }
    }
    entries.len() == n
}

/// `Entry::phase`: the step waits for a square without a starting square (after a side step
/// or a Grab), with the stack of pushes [`CHAIN`] holds: this machine came to the wait itself,
/// or the bridge loaded the waiting step and knows the stack.
pub const PH_OPEN: u8 = 1 << 0;
/// `Entry::phase`, set only by the bridge on a loaded step: a pushback square on the field is
/// locked (a push of a chain is on the engine's stack). The bridge fills [`CHAIN`] from the
/// position ([`chains_full`]) and clears the bit before the step runs.
pub const PH_LOCKED: u8 = 1 << 2;

/// The number of pushes a [`CHAIN`] word holds.
pub const fn chain_len(w: i16) -> usize {
    (w & 7) as usize
}

/// The direction of push `i` of a [`CHAIN`] word.
pub const fn chain_dir(w: i16, i: usize) -> Dir {
    DIRS[((w >> (3 + 3 * i)) & 7) as usize]
}

/// A [`CHAIN`] word with one more push, in `dir`; `None` when it holds [`CHAIN_MAX`].
pub const fn chain_with(w: i16, dir: Dir) -> Option<i16> {
    let k = chain_len(w);
    if k >= CHAIN_MAX {
        return None;
    }
    Some((w & !7) | (dir as i16) << (3 + 3 * k) | (k as i16 + 1))
}

/// The squares the pushes of the stack chose, from the root square ([`root_square`]), and their
/// number; `None` when a square is off the pitch (the root of a non-empty stack too) or the
/// stack holds more than [`CHAIN_CAP`].
fn chain_squares(pos: &Position, e: &Entry, h: &Held) -> Option<([Coord; CHAIN_CAP], usize)> {
    let k = chain_count(e, h);
    let mut out = [Coord::NONE; CHAIN_CAP];
    if k == 0 {
        return Some((out, 0));
    }
    if k > CHAIN_CAP || chain_len(e.p[CHAIN]) > CHAIN_MAX {
        return None;
    }
    let mut c = root_square(pos, h);
    if !c.is_on_pitch() {
        return None;
    }
    for (i, slot) in out.iter_mut().enumerate().take(k) {
        c = c.step(chain_dir_at(e, h, i), 1);
        if !c.is_on_pitch() {
            return None;
        }
        *slot = c;
    }
    Some((out, k))
}

/// The pushes of the stack, first first: the player each moves and the square it chose (the
/// first moves the player on the root square, each later one the player on the square before).
/// `None` when a square of the chain holds nobody.
fn chain_pushes(pos: &Position, e: &Entry, h: &Held) -> Option<([(Slot, Coord); CHAIN_CAP], usize)> {
    let (squares, k) = chain_squares(pos, e, h)?;
    let mut out = [(NO_SLOT, Coord::NONE); CHAIN_CAP];
    if k == 0 {
        return Some((out, 0));
    }
    let mut player = pos.board.player_at(root_square(pos, h));
    for i in 0..k {
        if player == NO_SLOT {
            return None;
        }
        out[i] = (player, squares[i]);
        player = pos.board.player_at(squares[i]);
    }
    (player != NO_SLOT).then_some((out, k))
}

/// The stacks of pushes (up to [`CHAIN_CAP`] long, as [`Chain`]s) that end on `last` (with its
/// direction, when given) and that the position admits: each square chosen from three squares
/// on the pitch that all held a player (the first behind the game's defender, each later one
/// behind the square before, within one eighth of a turn of the push before), nobody having
/// moved. Up to four are written to `out`; the number found is returned. For the bridge, which
/// enters a waiting step inside a chain: the engine's JSON holds the last square, not the stack.
pub fn chains_full(pos: &Position, last: Coord, last_dir: Option<Dir>, out: &mut [Chain; 4]) -> usize {
    let d = pos.g.defender;
    if d == NO_SLOT || !pos.board.coord(d).is_on_pitch() || !last.is_on_pitch() {
        return 0;
    }
    let from = pos.board.coord(d);
    let mut found = 0;
    for d0 in DIRS {
        let i = d0 as usize;
        // Some direction the first push may have come from offers `d0` as a chain square.
        let offered = [DIRS[(i + 7) % 8], d0, DIRS[(i + 1) % 8]].iter().any(|init| squares(pos, from, *init) == Squares::Chain);
        if offered {
            walk(pos, from.step(d0, 1), d0, Chain::EMPTY.with(d0), last, last_dir, out, &mut found);
        }
    }
    found
}

/// [`chains_full`] for a waiting step the bridge loads with [`PH_LOCKED`]: the last square is
/// the starting square (selected and locked, with its direction), or, without one, the square
/// of the chain-pushed player who side-stepped (the one player other than the game's defender
/// in `side_yes`, the players whose Side Step answer is "yes": the whole map, which the bridge
/// reads from the engine's). 0 for anything else.
pub fn loaded_chains_full(pos: &Position, e: &Entry, side_yes: &[Slot], out: &mut [Chain; 4]) -> usize {
    let word = e.p[STARTING_SQUARE];
    if word != 0 {
        if (word - 1) & (SQ_LOCKED | SQ_SELECTED) != SQ_LOCKED | SQ_SELECTED {
            return 0;
        }
        let (c, d) = square_of(word);
        return chains_full(pos, c, Some(d), out);
    }
    let mut n = 0;
    let mut last = Coord::NONE;
    for s in side_yes {
        if *s != pos.g.defender {
            n += 1;
            last = pos.board.coord(*s);
        }
    }
    if n != 1 {
        return 0;
    }
    chains_full(pos, last, None, out)
}

/// [`chains_full`] from the chain square `at`, reached in `dir`, with the stack `c` so far.
#[allow(clippy::too_many_arguments)]
fn walk(pos: &Position, at: Coord, dir: Dir, c: Chain, last: Coord, last_dir: Option<Dir>, out: &mut [Chain; 4], found: &mut usize) {
    if !at.is_on_pitch() || pos.board.player_at(at) == NO_SLOT {
        return;
    }
    if at == last && last_dir.map_or(true, |l| l == dir) {
        if *found < out.len() {
            out[*found] = c;
        }
        *found += 1;
    }
    if c.n as usize >= CHAIN_CAP || squares(pos, at, dir) != Squares::Chain {
        return;
    }
    for (next, side) in behind(at, dir) {
        walk(pos, next, side, c.with(side), last, last_dir, out, found);
    }
}

pub const FIELDS: &[Field] = &[
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::new("startingPushbackSquare", STARTING_SQUARE, FieldKind::PushbackSquare, 0),
    Field::new("usingSideStep", SIDE_STEP, FieldKind::PlayerAnswer, 0),
    Field::new("usingStandFirm", STAND_FIRM, FieldKind::PlayerAnswer, 0),
    Field::flag("usingGrab", GRAB).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `Direction::name`, in the engine's order.
pub const DIR_NAMES: [&str; 8] = ["North", "Northeast", "East", "Southeast", "South", "Southwest", "West", "Northwest"];

/// `Direction`, in the engine's order.
pub const DIRS: [Dir; 8] = [Dir::North, Dir::Northeast, Dir::East, Dir::Southeast, Dir::South, Dir::Southwest, Dir::West, Dir::Northwest];

const SQ_HOME_CHOICE: i16 = 1 << 12;
const SQ_SELECTED: i16 = 1 << 13;
const SQ_LOCKED: i16 = 1 << 14;

/// A `PushbackSquare` as a payload word and parameter value: x (bits 0-4), y (5-8), the
/// direction (9-11), `home_choice`, `selected`, `locked`, all plus one; 0 is "no square". The
/// square is on the pitch.
pub const fn square_word(c: Coord, dir: Dir, home_choice: bool, selected: bool, locked: bool) -> i16 {
    let mut w = c.x as i16 | (c.y as i16) << 5 | (dir as i16) << 9;
    if home_choice {
        w |= SQ_HOME_CHOICE;
    }
    if selected {
        w |= SQ_SELECTED;
    }
    if locked {
        w |= SQ_LOCKED;
    }
    w + 1
}

/// The square and direction of a [`square_word`] that is not 0.
pub const fn square_of(word: i16) -> (Coord, Dir) {
    let w = word - 1;
    (Coord::new((w & 31) as i8, ((w >> 5) & 15) as i8), DIRS[((w >> 9) & 7) as usize])
}

/// The player the coming push moves (`state.defender`, `chain_pushed_player`) and his square:
/// with an empty stack of pushes the game's defender, on the starting square (or, waiting
/// without one after a side step or a Grab, on his own); else the player on the square the
/// last push chose, which is the starting square while there is one. `None` for anything else
/// (nobody on the starting square, a chain that does not fit the position).
///
/// (m37 r14) The player on the starting square of an empty stack is the one pushed, whoever he
/// is (`state.defender = fieldModel.getPlayer(defenderCoordinate)`): in a multiple block the
/// other target's chain may have pushed someone onto the square of this one. His square is
/// then the root of the chain ([`hold_root`]).
pub fn waiting_player(pos: &Position, e: &Entry, h: &Held) -> Option<(Slot, Coord)> {
    let word = e.p[STARTING_SQUARE];
    let d = pos.g.defender;
    if d == NO_SLOT {
        return None;
    }
    let (squares, k) = chain_squares(pos, e, h)?;
    if k == 0 {
        if word == 0 {
            let at = root_square(pos, h);
            if e.phase & PH_OPEN == 0 || !at.is_on_pitch() {
                return None;
            }
            let x = pos.board.player_at(at);
            return (x != NO_SLOT).then_some((x, at));
        }
        if (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0 {
            return None;
        }
        let (square, _) = square_of(word);
        let x = pos.board.player_at(square);
        return (x != NO_SLOT).then_some((x, square));
    }
    let last = squares[k - 1];
    let x = pos.board.player_at(last);
    if x == NO_SLOT || x == pos.board.player_at(root_square(pos, h)) {
        return None;
    }
    if word == 0 {
        return (e.phase & PH_OPEN != 0).then_some((x, last));
    }
    if (word - 1) & (SQ_LOCKED | SQ_SELECTED) != SQ_LOCKED | SQ_SELECTED || square_of(word) != (last, chain_dir_at(e, h, k - 1)) {
        return None;
    }
    Some((x, last))
}

/// One entry of an answer map: slot + 1 in bits 0-6, the answer in bit 7.
const fn answer_byte(player: Slot, answer: bool) -> u16 {
    (player as u16 + 1) | (answer as u16) << 7
}

/// The answer an answer map word holds for `player`.
pub fn answer_of(word: i16, player: Slot) -> Option<bool> {
    let w = word as u16;
    [w & 0xff, w >> 8].into_iter().find(|b| *b != 0 && b & 0x7f == player as u16 + 1).map(|b| b & 0x80 != 0)
}

/// The answer map word with `player`'s answer put in (`HashMap::insert`); `None` when the map
/// holds two other players.
pub fn answer_set(word: i16, player: Slot, answer: bool) -> Option<i16> {
    let w = word as u16;
    let mut entries = [w & 0xff, w >> 8];
    let mine = player as u16 + 1;
    if let Some(e) = entries.iter_mut().find(|b| **b != 0 && **b & 0x7f == mine) {
        *e = answer_byte(player, answer);
    } else if let Some(e) = entries.iter_mut().find(|b| **b == 0) {
        *e = answer_byte(player, answer);
    } else {
        return None;
    }
    // The lower slot first; an empty entry last.
    let key = |b: u16| if b == 0 { u16::MAX } else { b & 0x7f };
    if key(entries[1]) < key(entries[0]) {
        entries.swap(0, 1);
    }
    Some((entries[0] | entries[1] << 8) as i16)
}

/// The answer map word of up to two players (the bridge's conversion of the engine's map);
/// `None` for more, or for one player twice.
pub fn answer_map(entries: &[(Slot, bool)]) -> Option<i16> {
    if entries.len() > 2 || (entries.len() == 2 && entries[0].0 == entries[1].0) {
        return None;
    }
    let mut w = 0;
    for (player, answer) in entries {
        w = answer_set(w, *player, *answer)?;
    }
    Some(w)
}

/// `PlayerAction::is_blitzing`.
pub(crate) fn is_blitzing(a: Option<PlayerAction>) -> bool {
    matches!(
        a,
        Some(
            PlayerAction::Blitz
                | PlayerAction::BlitzSelect
                | PlayerAction::BlitzMove
                | PlayerAction::PutridRegurgitationMove
                | PlayerAction::KickEmBlitz
        )
    )
}

/// What `execute_step` comes to with an empty stack of pushes and a starting square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Unported,
    /// (m37 r12) No starting square: the step waits as it is (the engine's bare `cont()`).
    Wait,
    /// The Stand Firm question is open.
    AskStandFirm,
    /// The Side Step question is open.
    AskSideStep,
    /// The defender stands firm or is rooted: no push.
    StandsFirm,
    /// The defender is chomped: no push.
    Chomped,
    /// The defender side-steps: the step waits for his square without a starting square.
    SideSteps,
    /// The step waits for the coach's square behind the defender.
    Regular,
    /// No square behind the defender: he goes into the crowd.
    Crowd,
    /// The Grab question is open.
    AskGrab,
    /// The attacker grabs: the step waits for one of the free squares around the defender,
    /// without a starting square.
    Grabs,
}

/// The hooks of `execute_step` for the player on the starting square (the game's defender, or
/// the player a chain push reaches): Take Root and Monstrous Mouth (priority 1), Stand Firm
/// (2), Side Step (4), Grab (5). The answer maps are updated as the hooks update them.
pub fn hooks(pos: &Position, e: &mut Entry, h: &mut Held) -> Outcome {
    hooks_rec(pos, e, h, None)
}

/// (F17.1) The skill-use records the hooks make in one run: Stand Firm's (`pre`, before the Eye
/// Gouge hook) and Side Step's (`post`, after it). Each hook makes at most one.
#[derive(Default, Clone, Copy)]
pub(crate) struct HookReps {
    pub pre: Option<crate::report::Rep>,
    pub post: Option<crate::report::Rep>,
    /// The strip-ball event of a hook that ends the push with the ball held (after `pre`).
    pub event: Option<crate::report::Rep>,
}

/// [`hooks`], with the records in `reps` when it is given.
fn hooks_rec(pos: &Position, e: &mut Entry, h: &mut Held, mut reps: Option<&mut HookReps>) -> Outcome {
    use crate::report::{su, Rep};
    let word = e.p[STARTING_SQUARE];
    if word == 0 {
        // (m37 r12) No starting square: the engine runs no hook and, with nothing to push,
        // returns `cont()` (step_pushback.rs :313, :587-589): it waits, nothing changed.
        return Outcome::Wait;
    }
    let Some((defender, square)) = waiting_player(pos, e, h) else {
        // (m37 r14, class a) A starting square with nobody on it, a locked square with no chain
        // push, or a chain the board does not hold: the step's own state, which only this step
        // changes while it waits (the block publishes the defender's occupied square, a chain
        // push locks the square it moves onto, and the chain is held whole in the continuation).
        debug_assert!(false, "Pushback: the starting square and the chain do not fit the position");
        return Outcome::Unported;
    };
    let (_, dir) = square_of(word);
    let k = chain_count(e, h);
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT || defender == attacker {
        // (m37 r12, class a) A push is made in a block action (the acting player is set),
        // and the pushed player stands behind the defender, away from the attacker: the
        // squares behind a player never hold the player who pushes him.
        debug_assert!(false, "Pushback: no attacker, or the attacker on the starting square");
        return Outcome::Unported;
    }
    let d = &pos.players[defender as usize];
    let a = &pos.players[attacker as usize];
    let state = pos.board.state(defender);
    // Take Root and Monstrous Mouth (both priority 1) end the push and stop the other hooks. (m37
    // r11) A defender who is both: the engine's order of the two is its registry's HashMap
    // order, but either hook ends the push the same way. The chomped one publishes the cleared
    // starting square once more, first, and the parameters' last values are the same, so the
    // position after the step is the same. Only the strip-ball event's text differs (F17.1: the
    // fast record names the chomped one; the engine's may name the rooted one). Taken as chomped.
    // The strip-ball events: `ReportEvent("Strip ball is prevented as the player is ...")` when
    // the pushed player holds the ball (Stand Firm and Take Root: a ball not moving; Monstrous
    // Mouth: any ball on his square).
    let on_ball = pos.g.ball.is_some() && pos.g.ball == pos.board.coord(defender);
    let strip_event = |code: u8| Some(Rep::Event { code });
    match state.map_or((false, false), |s| (s.is_rooted(), s.is_chomped())) {
        (true, false) => {
            if let Some(r) = reps.as_deref_mut() {
                if on_ball && !pos.g.ball_moving {
                    r.event = strip_event(crate::report::event::STRIP_BALL_ROOTED);
                }
            }
            return Outcome::StandsFirm;
        }
        (_, true) => {
            if let Some(r) = reps.as_deref_mut() {
                if on_ball {
                    r.event = strip_event(crate::report::event::STRIP_BALL_CHOMPED);
                }
            }
            return Outcome::Chomped;
        }
        (false, false) => {}
    }
    // Grab is found by the skill and cancels Side Step by its two properties; Eye Gouge is
    // found by its property; Stand Firm asks for the skill, Side Step for the property. (m37
    // r13, class a) In bb2025 each of these properties belongs to its skill only and the skill
    // has it, and no temporary grant carries one
    // (`the_hooks_skills_and_their_properties_go_together`): one without the other never
    // happens.
    let grab = a.has_skill(SkillId::Grab);
    let stand_firm = d.has_skill(SkillId::StandFirm);
    let side_step = d.has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE);
    if grab != a.has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE)
        || grab != a.has_prop(prop::CANCELS_CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE)
        || a.has_skill(SkillId::EyeGouge) != a.has_prop(prop::CAN_REMOVE_OPPONENT_ASSISTS)
        || stand_firm != d.has_prop(prop::CAN_REFUSE_TO_BE_PUSHED)
        || side_step != (d.has_skill(SkillId::Sidestep) || d.has_skill(SkillId::SideStep))
    {
        debug_assert!(false, "Pushback: a hook's skill without its property, or the property without the skill");
        return Outcome::Unported;
    }
    let mut firm = answer(e, h, STAND_FIRM, defender, k);
    let side = answer(e, h, SIDE_STEP, defender, k);
    // The tackle zones the two skills ask for: with an empty stack of pushes
    // `old_defender_state.has_tacklezones()` (a step without the old state counts as "has
    // tackle zones" in the engine, and the word 0 cannot tell); in a chain the pushed player's
    // present state (none counts as "has").
    let tacklezones = if k == 0 {
        // (m37 r12) The word 0 is "no old state": no step publishes the state 0 (an UNKNOWN
        // base; `set_param` asserts it), and the engine counts a missing state as having
        // tackle zones (`unwrap_or(true)`, stand_firm_behaviour.rs :88).
        e.p[OLD_DEFENDER_STATE] == 0 || crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]).has_tacklezones()
    } else {
        state.map_or(true, |s| s.has_tacklezones())
    };
    if stand_firm {
        let cancelled = a.has_prop(prop::CANCELS_CAN_REFUSE_TO_BE_PUSHED)
            && is_blitzing(pos.acting.action)
            && is_home_slot(attacker) != is_home_slot(defender);
        if !tacklezones || cancelled {
            // `ReportSkillUse(pushed, Stand Firm, false, NO_TACKLEZONE)`, else
            // `(attacker, the cancelling skill, true, CANCEL_STAND_FIRM)`.
            if let Some(r) = reps.as_deref_mut() {
                r.pre = if !tacklezones {
                    Some(Rep::SkillUse { slot: defender, skill: SkillId::StandFirm, used: false, use_: su::NO_TACKLEZONE, null_skill: false })
                } else {
                    SkillId::ALL
                        .iter()
                        .copied()
                        .find(|s| a.has_skill(*s) && crate::props::skill_props(*s).has(prop::CANCELS_CAN_REFUSE_TO_BE_PUSHED))
                        .map(|skill| Rep::SkillUse { slot: attacker, skill, used: true, use_: su::CANCEL_STAND_FIRM, null_skill: false })
                };
            }
            firm = Some(false);
            if !set_answer(e, h, STAND_FIRM, defender, k, false) {
                // (m37 r14, class a) A chain position past CHAIN_CAP: no chain is that long.
                debug_assert!(false, "Pushback: a chain position past CHAIN_CAP");
                return Outcome::Unported;
            }
        }
        match firm {
            None => return Outcome::AskStandFirm,
            Some(true) => {
                // `ReportSkillUse(pushed, Stand Firm, true, AVOID_PUSH)`.
                if let Some(r) = reps.as_deref_mut() {
                    r.pre = Some(Rep::SkillUse { slot: defender, skill: SkillId::StandFirm, used: true, use_: su::AVOID_PUSH, null_skill: false });
                    if on_ball && !pos.g.ball_moving {
                        r.event = strip_event(crate::report::event::STRIP_BALL_STANDING_FIRM);
                    }
                }
                return Outcome::StandsFirm;
            }
            Some(false) => {}
        }
    }
    // `free_square_around_defender`.
    let free = square.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT);
    // Grab cancels the Side Step of the game's defender (of no chain-pushed player), unless the
    // attacker blitzes without the option or has a property Grab conflicts with.
    let blitz_grab = !is_blitzing(pos.acting.action) || pos.g.options & opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ != 0;
    let grab_void = a.has_prop(prop::FORCE_SECOND_BLOCK) || a.has_prop(prop::MOVES_RANDOMLY);
    let grab_cancels = defender == pos.g.defender && grab && blitz_grab && !grab_void;
    if side_step && side.unwrap_or(true) && tacklezones && free && !grab_cancels {
        return match side {
            None => Outcome::AskSideStep,
            _ => Outcome::SideSteps,
        };
    }
    // Side Step without tackle zones: `ReportSkillUse(the game's defender, Sidestep, false,
    // NO_TACKLEZONE)` (the engine names the game's defender and the skill Sidestep literally).
    if side_step && !tacklezones {
        if let Some(r) = reps.as_deref_mut() {
            r.post = Some(Rep::SkillUse { slot: pos.g.defender, skill: SkillId::Sidestep, used: false, use_: su::NO_TACKLEZONE, null_skill: false });
        }
    }
    // Grab (priority 5), unless it was declined: with a free square around the defender, in a
    // block action of an attacker next to him. With the regular squares all free it is used
    // without a question; with an occupied one, or with none, the attacker is asked.
    if grab_applies(pos, e, square) {
        if e.p[GRAB] == 0 && squares(pos, square, dir) != Squares::Free {
            return Outcome::AskGrab;
        }
        return Outcome::Grabs;
    }
    // The step waits with free squares and with three occupied ones (a chain push must start);
    // without squares the defender goes into the crowd.
    if squares(pos, square, dir) == Squares::Crowd {
        return Outcome::Crowd;
    }
    Outcome::Regular
}

/// The condition of the Grab hook for the player on `square` (the game's defender or a
/// chain-pushed player): the acting player has Grab and has not declined it, a square around
/// the pushed player is free, the action is a block action (a blitz is none) or a Multiple
/// Block, the attacker stands next to the square and has no property Grab conflicts with
/// (Frenzy's, Ball and Chain's). No bb2025 skill of the pushed player cancels Grab.
fn grab_applies(pos: &Position, e: &Entry, square: Coord) -> bool {
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return false;
    }
    let a = &pos.players[attacker as usize];
    let action = pos.acting.action;
    a.has_skill(SkillId::Grab)
        && e.p[GRAB] != 1
        && square.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT)
        && (!is_blitzing(action) || pos.g.options & opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ != 0)
        // `is_adjacent || is_vicious_vines` (12-26): the vines reach a pushed player two squares away.
        && (action == Some(PlayerAction::ViciousVines)
            || (pos.board.coord(attacker).is_some() && pos.board.coord(attacker).is_adjacent(square)))
        && !(a.has_prop(prop::FORCE_SECOND_BLOCK) || a.has_prop(prop::MOVES_RANDOMLY))
        && matches!(
            action,
            Some(
                PlayerAction::Block
                    | PlayerAction::ViciousVines
                    | PlayerAction::BreatheFire
                    | PlayerAction::Chainsaw
                    | PlayerAction::Stab
                    | PlayerAction::ProjectileVomit
                    | PlayerAction::Chomp
                    | PlayerAction::MultipleBlock
            )
        )
}

/// The push into the crowd of the pushed player `defender`, who stands on `square`: the crowd
/// injury (`InjuryTypeCrowdPush`, or `InjuryTypeCrowdPushForSpp` with the acting player as its
/// attacker when the playing team has the Fan Interaction prayer and pushes an opponent), the
/// player off the pitch, his ball thrown in from his square, a turnover for a player of the
/// playing team, and the step's two parameters. `false`: an injury that is not held.
fn crowd_push<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, defender: Slot, square: Coord) -> bool {
    let same_team = ctx.pos.is_active_team(defender);
    let for_spp = ctx.pos.g.fan_interaction[!ctx.pos.g.home_playing as usize] && !same_team;
    let attacker = if for_spp { ctx.pos.acting.slot } else { NO_SLOT };
    let Some(injury) = handle_crowd_push(ctx, attacker, defender) else { return false };
    let pos = &mut ctx.pos;
    fx.publish(ParamKey::InjuryResult, injury.pack());
    pos.board.remove_coord(defender);
    if pos.g.ball == square {
        pos.g.ball = Coord::NONE;
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1);
        fx.publish(ParamKey::ThrowInCoordinate, square.pack() as i32);
    }
    // `CROWD_TURNOVER_BB2025`: with or without the ball.
    if same_team {
        fx.publish(ParamKey::EndTurn, 1);
    }
    e.p[STARTING_SQUARE] = 0;
    fx.publish(ParamKey::DefenderPushed, 1);
    fx.publish(ParamKey::StartingPushbackSquare, 0);
    true
}

/// What `find_pushback_squares_standard` offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Squares {
    /// The free ones of the three squares.
    Free,
    /// All three are on the pitch and occupied: the push goes on with the player on the one
    /// the coach picks.
    Chain,
    /// None: a push into the crowd.
    Crowd,
}

/// The three squares behind `from` seen along `dir`, in the engine's order.
fn behind(from: Coord, dir: Dir) -> [(Coord, Dir); 3] {
    let d = dir as usize;
    [DIRS[(d + 7) % 8], dir, DIRS[(d + 1) % 8]].map(|side| (from.step(side, 1), side))
}

/// `find_pushback_squares_standard`.
fn squares(pos: &Position, from: Coord, dir: Dir) -> Squares {
    let three = behind(from, dir);
    let on_pitch = three.iter().filter(|(c, _)| c.is_on_pitch()).count();
    if three.iter().any(|(c, _)| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT) {
        Squares::Free
    } else if on_pitch == 3 {
        Squares::Chain
    } else {
        Squares::Crowd
    }
}

/// `push_player` without its parameters: the player moves (a ball at rest on his square goes
/// along) and the move squares are updated. `Ok(true)`: he was pushed onto a moving ball.
fn push_player(pos: &mut Position, player: Slot, to: Coord) -> Result<bool, ()> {
    let old = pos.board.coord(player);
    if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
        pos.g.ball = to;
    }
    pos.board.set_coord(player, to);
    if update_move_squares(pos, false).is_err() {
        return Err(());
    }
    Ok(pos.g.ball_moving && pos.g.ball == to)
}

/// The parameters of one `push_player`.
fn publish_push(fx: &mut Fx, player: Slot, on_ball: bool) {
    if on_ball {
        fx.publish(ParamKey::CatchScatterThrowInMode, SCATTER_BALL);
        fx.publish(ParamKey::PushedOnBall, 1);
    }
    fx.publish(ParamKey::PlayerEnteringSquare, player as i32);
    fx.publish(ParamKey::PlayerWasPushed, 1);
}

/// The pushes of the stack made, last first (`while (!pushbackStack.isEmpty())`): each player
/// onto the square his push chose, which the push after it emptied; `first` (the player of the
/// last push, already moved or gone) is not among them. Then the parameters of each push, in
/// that order. `false`: the move squares could not be updated.
fn pop_pushes(pos: &mut Position, fx: &mut Fx, pushes: &[(Slot, Coord); CHAIN_CAP], k: usize, first: Option<(Slot, bool)>) -> bool {
    let mut made = [(NO_SLOT, false); CHAIN_CAP + 1];
    let mut n = 0;
    if let Some(f) = first {
        made[0] = f;
        n = 1;
    }
    for i in (0..k).rev() {
        let (player, to) = pushes[i];
        let Ok(on_ball) = push_player(pos, player, to) else { return false };
        made[n] = (player, on_ball);
        n += 1;
    }
    for (player, on_ball) in &made[..n] {
        publish_push(fx, *player, *on_ball);
    }
    true
}

/// `execute_step`: the hooks for the player on the starting square, and what they come to.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, h: &mut Held, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let before = *e;
    let pushed_now = waiting_player(&ctx.pos, e, h);
    let mut reps = HookReps::default();
    let outcome = hooks_rec(&ctx.pos, e, h, if D::RECORDS { Some(&mut reps) } else { None });
    if D::RECORDS && outcome != Outcome::Unported {
        if let Some(r) = reps.pre {
            ctx.dice.report(r);
        }
        if let Some(r) = reps.event {
            ctx.dice.report(r);
        }
    }
    // Eye Gouge (priority 3: after a Stand Firm that did not end the hooks, before Side Step
    // and Grab) marks the game's defender, each time the hooks run for him.
    let defender = ctx.pos.g.defender;
    let old_state = if defender == NO_SLOT { None } else { ctx.pos.board.state(defender) };
    let pushed_now = if matches!(outcome, Outcome::Unported | Outcome::Wait) { None } else { pushed_now };
    if !matches!(outcome, Outcome::Unported | Outcome::Wait | Outcome::AskStandFirm | Outcome::StandsFirm | Outcome::Chomped)
        && pushed_now.is_some_and(|(x, _)| x == defender)
        && ctx.pos.players[ctx.pos.acting.slot as usize].has_skill(SkillId::EyeGouge)
    {
        if let Some(s) = old_state {
            ctx.pos.board.set_state(defender, s.change_eye_gouged(true));
        }
        // `ReportSkillUse(attacker, Eye Gouge, true, EYE_GOUGED)`.
        if D::RECORDS {
            let slot = ctx.pos.acting.slot;
            ctx.dice.report(crate::report::Rep::SkillUse { slot, skill: SkillId::EyeGouge, used: true, use_: crate::report::su::EYE_GOUGED, null_skill: false });
        }
    }
    if D::RECORDS && outcome != Outcome::Unported {
        if let Some(r) = reps.post {
            ctx.dice.report(r);
        }
        // `ReportPushback(pushed player, pushbackMode)` when the hooks (or the push into the
        // crowd, which cannot fail here but for a refusal that discards the apply) cleared the
        // starting square.
        use crate::report::pushback_mode as m;
        let mode = match outcome {
            Outcome::StandsFirm | Outcome::Chomped | Outcome::Crowd => Some(m::REGULAR),
            Outcome::SideSteps => Some(m::SIDE_STEP),
            Outcome::Grabs => Some(m::GRAB),
            _ => None,
        };
        if let (Some(mode), Some((pushed, _))) = (mode, pushed_now) {
            ctx.dice.report(crate::report::Rep::Pushback { defender: pushed, mode });
        }
        // The skill questions of the hooks (Stand Firm and Side Step to the pushed player's
        // coach, the timer stopped; Grab to the attacker's), and Side Step's squares chosen by
        // the opponent of the playing team (`waiting_for_opponent`).
        use crate::report::dialog_id as d;
        match outcome {
            Outcome::AskStandFirm | Outcome::AskSideStep => crate::report::show_dialog(&mut ctx.dice, d::SKILL_USE, true),
            Outcome::AskGrab => crate::report::show_dialog(&mut ctx.dice, d::SKILL_USE, false),
            Outcome::SideSteps => {
                if let Some((pushed, _)) = pushed_now {
                    if crate::board::is_home_slot(pushed) != ctx.pos.g.home_playing {
                        crate::report::dialog_op(&mut ctx.dice, crate::report::dlg_op::WAITING, true);
                    }
                }
            }
            _ => {}
        }
    }
    match outcome {
        Outcome::Unported => {
            *e = before;
            Flow::Unported
        }
        Outcome::AskStandFirm | Outcome::AskSideStep | Outcome::AskGrab | Outcome::Regular | Outcome::Wait => Flow::Continue,
        Outcome::Crowd => {
            // The pushed player goes into the crowd; then the pushes of the stack are made.
            let restore = |ctx: &mut Ctx<D>, e: &mut Entry| {
                // Its three callers below: two class a, one a bb2016 card property refused at
                // entry (entry::class_c); each is debug-asserted there.
                debug_assert!(false, "Pushback: a crowd push refused at entry or impossible");
                *e = before;
                if let Some(s) = old_state {
                    ctx.pos.board.set_state(defender, s);
                }
                Flow::Unported
            };
            // (m37 r7, class a) `hooks` came to Crowd through `waiting_player` (Some), whose
            // chain squares all hold a player (each was chosen among three occupied squares and
            // nobody moved since): both are debug-asserted. (m37 r8, class c) `handle_crowd_push`
            // refuses only a defender property no bb2025 player has (`injury::unfielded_props`,
            // the bb2016 cards), refused at entry.
            let Some((x, square)) = pushed_now else {
                debug_assert!(false, "Pushback: Crowd without a waiting player");
                return restore(ctx, e);
            };
            let Some((pushes, k)) = chain_pushes(&ctx.pos, e, h) else {
                debug_assert!(false, "Pushback: a chain square holds nobody");
                return restore(ctx, e);
            };
            if !crowd_push(ctx, e, fx, x, square) {
                debug_assert!(false, "Pushback: a bb2016 card property at a crowd push is refused at entry (entry::class_c)");
                return restore(ctx, e);
            }
            chain_clear(e, h);
            e.phase &= !PH_OPEN;
            // (m37 r7, class a) `update_move_squares` refuses nothing, so neither does
            // `pop_pushes`.
            if !pop_pushes(&mut ctx.pos, fx, &pushes, k, None) {
                debug_assert!(false, "Pushback: pop_pushes refused");
                return Flow::Unported;
            }
            Flow::Next
        }
        Outcome::Grabs => {
            // The free squares around the defender are the attacker's choice; the starting
            // square goes, and so does the answer (the engine keeps `grabbing` only while it
            // is "no"). An empty stack keeps its root.
            if let Some((_, square)) = pushed_now.filter(|_| chain_count(e, h) == 0) {
                hold_root(&ctx.pos, h, square);
            }
            e.p[STARTING_SQUARE] = 0;
            e.p[GRAB] = 0;
            e.phase |= PH_OPEN;
            Flow::Continue
        }
        Outcome::StandsFirm => {
            // No push: the squares and the stack of pushes go, the hook's parameters, then the
            // step's two.
            e.p[STARTING_SQUARE] = 0;
            chain_clear(e, h);
            fx.publish(ParamKey::FollowupChoice, 0);
            fx.publish(ParamKey::BallKnockedLoose, 0);
            fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
            fx.publish(ParamKey::DefenderPushed, 1);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            Flow::Next
        }
        Outcome::Chomped => {
            // The Monstrous Mouth hook publishes the cleared square itself, first.
            e.p[STARTING_SQUARE] = 0;
            chain_clear(e, h);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            fx.publish(ParamKey::FollowupChoice, 0);
            fx.publish(ParamKey::BallKnockedLoose, 0);
            fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
            fx.publish(ParamKey::DefenderPushed, 1);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            Flow::Next
        }
        Outcome::SideSteps => {
            // The squares around the pushed player are his team's choice; the starting square
            // goes. An empty stack keeps its root.
            if let Some((_, square)) = pushed_now.filter(|_| chain_count(e, h) == 0) {
                hold_root(&ctx.pos, h, square);
            }
            e.p[STARTING_SQUARE] = 0;
            e.phase |= PH_OPEN;
            Flow::Continue
        }
    }
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let mut h = Held::of(fx.conts());
    let flow = execute(ctx, e, &mut h, fx);
    h.put(fx);
    flow
}

/// `handle_command`: the answer to the open skill question, or CLIENT_PUSHBACK; then
/// `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let mut h = Held::of(fx.conts());
    let flow = command_held(ctx, e, &mut h, a, fx);
    h.put(fx);
    flow
}

fn command_held<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, h: &mut Held, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::USE_SKILL {
        // The answer is filed against the player the open question named (the engine keeps
        // that question outside its JSON; the hooks, run again on the same state, name it).
        let mut probe = *e;
        let mut probe_h = *h;
        let Some((pushed, _)) = waiting_player(&ctx.pos, e, h) else { return Flow::Unported };
        let at = chain_count(e, h);
        let yes = a.a != 0;
        let map = match hooks(&ctx.pos, &mut probe, &mut probe_h) {
            Outcome::AskStandFirm => STAND_FIRM,
            Outcome::AskSideStep => SIDE_STEP,
            Outcome::AskGrab => GRAB,
            // No question is open: the engine runs the step again on an answer it does not
            // file. Not held.
            _ => return Flow::Unported,
        };
        if map == GRAB {
            e.p[GRAB] = yes as i16 + 1;
        } else if !set_answer(e, h, map, pushed, at, yes) {
            // (m37 r14, class a) A chain position past CHAIN_CAP: no chain is that long.
            debug_assert!(false, "Pushback: a chain position past CHAIN_CAP");
            return Flow::Unported;
        }
        return execute(ctx, e, h, fx);
    }
    if a.kind != act::PUSH_TO {
        return Flow::Unported;
    }
    let to = Coord::unpack(a.a);
    // The player this push moves (`chain_pushed_player`): the game's defender, or the player
    // on the square the last push of the stack chose; waiting without a starting square (after
    // a side step or a Grab) only with [`PH_OPEN`].
    let Some((player, from)) = waiting_player(&ctx.pos, e, h) else { return Flow::Unported };
    if !to.is_on_pitch() || to == from {
        return Flow::Unported;
    }
    let word = e.p[STARTING_SQUARE];
    if ctx.pos.board.player_at(to) != NO_SLOT {
        // A push onto an occupied square goes on the stack: the engine makes the chosen square
        // (one of the regular squares it offered, all three occupied) the starting square,
        // selected and locked, and runs again for the player standing there.
        if word == 0 {
            return Flow::Unported;
        }
        let (square, dir) = square_of(word);
        if squares(&ctx.pos, square, dir) != Squares::Chain {
            return Flow::Unported;
        }
        let Some((_, side)) = behind(square, dir).into_iter().find(|(c, _)| *c == to) else { return Flow::Unported };
        let (before, before_h) = (*e, *h);
        if chain_count(e, h) == 0 {
            hold_root(&ctx.pos, h, square);
        }
        if !chain_append(e, h, side) {
            // (m37 r14, class a) A push past CHAIN_CAP: a chain moves each of the 21 players
            // other than the attacker at most once.
            debug_assert!(false, "Pushback: a chain past CHAIN_CAP");
            *h = before_h;
            return Flow::Unported;
        }
        e.p[STARTING_SQUARE] = square_word(to, side, ctx.pos.g.home_playing, true, true);
        e.phase &= !PH_OPEN;
        let flow = execute(ctx, e, h, fx);
        if flow == Flow::Unported {
            *e = before;
            *h = before_h;
        }
        return flow;
    }
    // A free square: this push and then those of the stack are made, last first.
    let Some((pushes, k)) = chain_pushes(&ctx.pos, e, h) else { return Flow::Unported };
    // `execute_step`'s `UtilServerDialog.hideDialog`.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let Ok(on_ball) = push_player(pos, player, to) else { return Flow::Unported };
    e.p[STARTING_SQUARE] = 0;
    chain_clear(e, h);
    e.phase &= !PH_OPEN;
    fx.publish(ParamKey::DefenderPushed, 1);
    fx.publish(ParamKey::StartingPushbackSquare, 0);
    if !pop_pushes(pos, fx, &pushes, k, Some((player, on_ball))) {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => {
                // (m37 r12, class a) The blocks publish the defender's state on the pitch, never
                // the state 0, which the word keeps for "none" (`hooks`).
                debug_assert!(w != 0, "Pushback: an old defender state 0");
                e.p[OLD_DEFENDER_STATE] = w
            }
            None => return Recv::Unknown,
        },
        ParamKey::StartingPushbackSquare => {
            if p.v < 0 || p.v > i16::MAX as i32 {
                return Recv::Unknown;
            }
            e.p[STARTING_SQUARE] = p.v as i16;
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-player answer map word as the payload holds it (the format `answer_set` writes):
    /// slot + 1 in bits 0-6, the answer in bit 7.
    fn answer_word(player: Slot, answer: bool) -> i16 {
        (player as i16 + 1) | (answer as i16) << 7
    }

    /// (m37 r13) The hooks' skills and their properties go together in bb2025: each property
    /// the hooks ask for belongs to its skill only, and the skill has it. (No bb2025 temporary
    /// grant carries any of them: the engine's `add_temporary_properties` grants Prevent
    /// Armour Modifications, Ignore Tackle Zones When Moving and Has To Miss Turn.) So the
    /// mismatch the hooks refuse is impossible.
    #[test]
    fn the_hooks_skills_and_their_properties_go_together() {
        use crate::props::skill_props;
        let only = |p: crate::props::Prop, skills: &[SkillId]| {
            for s in SkillId::ALL {
                assert_eq!(skill_props(s).has(p), skills.contains(&s), "{s:?} {p:?}");
            }
        };
        only(prop::CAN_PUSH_BACK_TO_ANY_SQUARE, &[SkillId::Grab]);
        only(prop::CANCELS_CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE, &[SkillId::Grab]);
        only(prop::CAN_REMOVE_OPPONENT_ASSISTS, &[SkillId::EyeGouge]);
        only(prop::CAN_REFUSE_TO_BE_PUSHED, &[SkillId::StandFirm]);
        only(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE, &[SkillId::Sidestep, SkillId::SideStep]);
    }
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The attacker on (5, 5) pushes the defender on (6, 5) east.
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::Pushback);
        let square = square_word(Coord::new(6, 5), Dir::East, true, false, false);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: square as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 }), Recv::Pass);
        e
    }

    fn place(c: &mut Ctx<SeededDice>, s: Slot, x: i8, y: i8) {
        c.pos.board.set_coord(s, Coord::new(x, y));
        c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    fn wait(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    fn push(c: &mut Ctx<SeededDice>, e: &mut Entry, to: Coord) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::PUSH_TO, to.pack(), 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// util_server_pushback.rs tests: `pushback_east_produces_three_squares`,
    /// `pushback_on_sideline_filters_out_of_bounds`, `pushback_prefers_free_squares_over_
    /// occupied`, `pushback_all_occupied_returns_all_three_for_crowd_push`.
    #[test]
    fn the_three_squares_lie_behind_the_defender() {
        // The live `squares` (`find_pushback_squares_standard`): free, a chain, the crowd.
        let mut c = game();
        assert_eq!(squares(&c.pos, Coord::new(6, 5), Dir::East), Squares::Free);
        place(&mut c, 41, 7, 4);
        place(&mut c, 42, 7, 5);
        assert_eq!(squares(&c.pos, Coord::new(6, 5), Dir::East), Squares::Free);
        place(&mut c, 43, 7, 6);
        assert_eq!(squares(&c.pos, Coord::new(6, 5), Dir::East), Squares::Chain);
        // Towards the sideline nothing is on the pitch.
        assert_eq!(squares(&c.pos, Coord::new(6, 0), Dir::North), Squares::Crowd);
        assert_eq!(squares(&c.pos, Coord::new(6, 0), Dir::Northeast), Squares::Free);
        // The word keeps the square.
        for (i, dir) in DIRS.iter().enumerate() {
            assert_eq!(*dir as usize, i);
            let w = square_word(Coord::new(25, 14), *dir, true, true, true);
            assert!(w > 0);
            assert_eq!(square_of(w), (Coord::new(25, 14), *dir));
        }
        assert_eq!(square_word(Coord::new(0, 0), Dir::North, false, false, false), 1);
    }

    /// `starting_square_with_free_adjacent_stays_cont`, `no_starting_square_stays_cont` (that
    /// wait is ported since m37 r12: the step waits as it is).
    #[test]
    fn a_free_square_waits_for_the_coach() {
        let mut c = game();
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        let mut e = Entry::new(StepId::Pushback);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, Entry::new(StepId::Pushback));
    }

    /// `push_to_command_with_empty_target_square_publishes_defender_pushed`,
    /// `starting_pushback_square_cleared_after_do_push`.
    #[test]
    fn the_push_moves_the_defender_and_publishes() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = push(&mut c, &mut e, Coord::new(7, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(7, 4));
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(
            out,
            vec![
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
    }

    /// `push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball`; a carried ball goes
    /// along.
    #[test]
    fn the_ball_is_pushed_along_or_scattered() {
        let mut c = game();
        c.pos.g.ball = Coord::new(7, 5);
        c.pos.g.ball_moving = true;
        let (flow, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[2], (ParamKey::CatchScatterThrowInMode, SCATTER_BALL));
        assert_eq!(out[3], (ParamKey::PushedOnBall, 1));
        assert_eq!(out.len(), 6);
        let mut c = game();
        c.pos.g.ball = Coord::new(6, 5);
        let (_, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(c.pos.g.ball, Coord::new(7, 5));
        assert_eq!(out.len(), 4);
    }

    /// `push_to_occupied_square_starts_chain_and_stays_cont` and the chain's end: three occupied
    /// squares wait; the push onto one makes it the locked starting square; the push of the
    /// player there moves him first, then the defender.
    #[test]
    fn a_chain_push_of_one_more_player() {
        let rig = || {
            let mut c = game();
            place(&mut c, 41, 7, 4);
            place(&mut c, 42, 7, 5);
            place(&mut c, 43, 7, 6);
            let mut e = step();
            assert_eq!(wait(&mut c, &mut e), Flow::Continue);
            assert_eq!(e, step());
            (c, e)
        };
        let (mut c, mut e) = rig();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 4)), (Flow::Continue, vec![]));
        assert_eq!(e.p[STARTING_SQUARE], square_word(Coord::new(7, 4), Dir::Northeast, true, true, true));
        assert_eq!(e.p[CHAIN], chain_with(0, Dir::Northeast).unwrap());
        assert_eq!((c.pos.board.coord(DEF), c.pos.board.coord(41)), (Coord::new(6, 5), Coord::new(7, 4)));
        // The bridge finds the same stack from the position.
        let mut found = [Chain::EMPTY; 4];
        assert_eq!(chains_full(&c.pos, Coord::new(7, 4), Some(Dir::Northeast), &mut found), 1);
        assert_eq!(found[0], chain_of(&e, &Held::NONE));
        let (flow, out) = push(&mut c, &mut e, Coord::new(8, 3));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(DEF), c.pos.board.coord(41)), (Coord::new(7, 4), Coord::new(8, 3)));
        assert_eq!((e.p[STARTING_SQUARE], e.p[CHAIN]), (0, 0));
        assert_eq!(
            out,
            vec![
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, 41),
                (ParamKey::PlayerWasPushed, 1),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
        // The ball under the chain-pushed player goes with him.
        let (mut c, mut e) = rig();
        c.pos.g.ball = Coord::new(7, 5);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        let (flow, out) = push(&mut c, &mut e, Coord::new(8, 5));
        assert_eq!((flow, out.len(), c.pos.g.ball), (Flow::Next, 6, Coord::new(8, 5)));
        // An occupied square that was not offered (a square behind the chain-pushed player is
        // free) is not held, and changes nothing.
        let (mut c, mut e) = rig();
        place(&mut c, 44, 8, 5);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        let waiting = e;
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)), (Flow::Unported, vec![]));
        assert_eq!((e, c.pos.board.coord(42)), (waiting, Coord::new(7, 5)));
        // A square that was not offered (one of the three is free).
        let mut c = game();
        place(&mut c, 41, 7, 4);
        let mut e = step();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 4)), (Flow::Unported, vec![]));
        assert_eq!(e, step());
        // (A stack that does not fit the position, nobody on its square, is class a since m37
        // r14: debug-asserted in `hooks`.)
    }

    /// The engine's `while (!pushbackStack.isEmpty())` with three pushes, and a chain that ends
    /// in the crowd: the last pushed player goes first, each player then onto the square the
    /// next one left, the parameters in that order; `chains_full` finds each stack.
    #[test]
    fn a_chain_of_three_pushes_and_a_chain_into_the_crowd() {
        let mut c = game();
        for (s, x, y) in [(41, 7, 4), (42, 7, 5), (43, 7, 6), (44, 8, 4), (45, 8, 5), (46, 8, 6)] {
            place(&mut c, s, x, y);
        }
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Continue, vec![]));
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)), (Flow::Continue, vec![]));
        assert_eq!(chain_len(e.p[CHAIN]), 2);
        assert_eq!((chain_dir(e.p[CHAIN], 0), chain_dir(e.p[CHAIN], 1)), (Dir::East, Dir::East));
        let mut found = [Chain::EMPTY; 4];
        assert_eq!(chains_full(&c.pos, Coord::new(8, 5), Some(Dir::East), &mut found), 1);
        assert_eq!(found[0], chain_of(&e, &Held::NONE));
        let (flow, out) = push(&mut c, &mut e, Coord::new(9, 6));
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            (c.pos.board.coord(45), c.pos.board.coord(42), c.pos.board.coord(DEF)),
            (Coord::new(9, 6), Coord::new(8, 5), Coord::new(7, 5))
        );
        let entering: Vec<i32> = out.iter().filter(|(k, _)| *k == ParamKey::PlayerEnteringSquare).map(|(_, v)| *v).collect();
        assert_eq!(entering, vec![45, 42, DEF as i32]);
        assert_eq!((e.p[CHAIN], e.p[STARTING_SQUARE]), (0, 0));
        c.pos.board.check().unwrap();

        // The defender on (6, 1) pushed north onto (6, 0), whose player has no square behind
        // him: he goes into the crowd, then the defender takes his square.
        let mut c = game();
        c.pos.board.set_coord(ATT, Coord::new(6, 2));
        c.pos.board.set_coord(DEF, Coord::new(6, 1));
        for (s, x, y) in [(41, 5, 0), (42, 6, 0), (43, 7, 0)] {
            place(&mut c, s, x, y);
        }
        let mut e = step();
        e.p[STARTING_SQUARE] = square_word(Coord::new(6, 1), Dir::North, true, false, false);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(42), c.pos.board.coord(DEF)), (Coord::NONE, Coord::new(6, 0)));
        assert_eq!(out[0].0, ParamKey::InjuryResult);
        assert_eq!(crate::injury::Injury::unpack(out[0].1).unwrap().defender, 42);
        assert_eq!(
            out[out.len() - 4..],
            [
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
        assert_eq!((e.p[CHAIN], e.p[STARTING_SQUARE]), (0, 0));
    }

    /// stand_firm_behaviour.rs and sidestep_behaviour.rs for a chain-pushed player (the stack
    /// of pushes is not empty: his present tackle zones count): Stand Firm is asked and, used,
    /// empties the stack (nobody moves); Side Step is asked and, used, offers the squares
    /// around him, after which the stack is made; Eye Gouge does not mark him.
    #[test]
    fn the_hooks_run_for_a_chain_pushed_player() {
        let rig = |skill: SkillId| {
            let mut c = game();
            place(&mut c, 41, 7, 4);
            place(&mut c, 42, 7, 5);
            place(&mut c, 43, 7, 6);
            with_skill(&mut c, 42, skill);
            with_skill(&mut c, ATT, SkillId::EyeGouge);
            let mut e = step();
            assert_eq!(wait(&mut c, &mut e), Flow::Continue);
            assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Continue, vec![]));
            (c, e)
        };
        // Stand Firm used: the stack goes, nobody moves.
        let (mut c, mut e) = rig(SkillId::StandFirm);
        assert_eq!(c.pos.board.state(42).unwrap().is_eye_gouged(), false);
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e.p[STAND_FIRM], answer_word(42, true));
        assert_eq!((e.p[CHAIN], c.pos.board.coord(DEF), c.pos.board.coord(42)), (0, Coord::new(6, 5), Coord::new(7, 5)));
        assert_eq!(out[0], (ParamKey::FollowupChoice, 0));
        // Declined: the regular wait for his square, then both pushes.
        let (mut c, mut e) = rig(SkillId::StandFirm);
        assert_eq!(answer(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)).0, Flow::Next);
        assert_eq!((c.pos.board.coord(42), c.pos.board.coord(DEF)), (Coord::new(8, 5), Coord::new(7, 5)));
        // Without tackle zones now, no question (his state, not the old defender state).
        let (mut c, mut e) = rig(SkillId::StandFirm);
        c.pos.board.set_state(42, PState(crate::pstate::PRONE | BIT_ACTIVE));
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(42, false));
        // Side Step used: the squares around him, then the stack.
        let (mut c, mut e) = rig(SkillId::Sidestep);
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Continue, vec![]));
        assert_eq!((e.p[STARTING_SQUARE], e.phase & PH_OPEN, chain_len(e.p[CHAIN])), (0, PH_OPEN, 1));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 6));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(42), c.pos.board.coord(DEF)), (Coord::new(6, 6), Coord::new(7, 5)));
        let entering: Vec<i32> = out.iter().filter(|(k, _)| *k == ParamKey::PlayerEnteringSquare).map(|(_, v)| *v).collect();
        assert_eq!(entering, vec![42, DEF as i32]);
        // A rooted chain-pushed player: the stack goes.
        let (mut c, mut e) = rig(SkillId::Block);
        c.pos.board.set_state(42, PState(STANDING | BIT_ACTIVE | BIT_ROOTED));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((e.p[CHAIN], c.pos.board.coord(DEF)), (0, Coord::new(6, 5)));
    }

    /// The answer maps hold two players (the defender and a chain-pushed player), the lower
    /// slot first, and refuse a third.
    #[test]
    fn an_answer_map_holds_two_players() {
        let w = answer_set(0, 42, true).unwrap();
        assert_eq!(w, answer_word(42, true));
        let w2 = answer_set(w, 40, false).unwrap();
        assert_eq!((answer_of(w2, 40), answer_of(w2, 42), answer_of(w2, 41)), (Some(false), Some(true), None));
        assert_eq!(w2 as u16 & 0xff, answer_word(40, false) as u16);
        assert_eq!(answer_set(w2, 42, false).map(|w| answer_of(w, 42)), Some(Some(false)));
        assert_eq!(answer_set(w2, 41, true), None);
        assert_eq!(answer_map(&[(42, true), (40, false)]), Some(w2));
        assert_eq!(answer_map(&[(1, true), (1, false)]), None);
        // The highest slot keeps its bits apart from the other entry's.
        let hi = answer_set(answer_word(0, true), 63, true).unwrap();
        assert_eq!((answer_of(hi, 0), answer_of(hi, 63)), (Some(true), Some(true)));
        // The chain word keeps its pushes apart.
        let mut w = 0;
        for (i, d) in [Dir::West, Dir::Northwest, Dir::North, Dir::Southeast].into_iter().enumerate() {
            w = chain_with(w, d).unwrap();
            assert_eq!(chain_len(w), i + 1);
        }
        assert!(w > 0);
        assert_eq!(
            (chain_dir(w, 0), chain_dir(w, 1), chain_dir(w, 2), chain_dir(w, 3)),
            (Dir::West, Dir::Northwest, Dir::North, Dir::Southeast)
        );
        assert_eq!(chain_with(w, Dir::East), None);
    }

    /// take_root_behaviour.rs and monstrous_mouth_behaviour.rs, the Pushback hooks: a rooted
    /// or chomped defender is not pushed, whatever the attacker's skills; the other hooks do
    /// not run.
    /// engine: monstrous_mouth_behaviour.rs::chomped_defender_forces_push
    #[test]
    fn a_rooted_or_chomped_defender_is_not_pushed() {
        // (m37 r11) Rooted and chomped: either hook (their order is the engine's HashMap order)
        // leaves the same position; taken as chomped.
        let both = BIT_ROOTED | crate::pstate::BIT_CHOMPED;
        for (bit, first) in [(BIT_ROOTED, ParamKey::FollowupChoice), (crate::pstate::BIT_CHOMPED, ParamKey::StartingPushbackSquare), (both, ParamKey::StartingPushbackSquare)] {
            let mut c = game();
            c.pos.board.set_state(DEF, PState(STANDING | bit));
            with_skill(&mut c, ATT, SkillId::Grab);
            with_skill(&mut c, DEF, SkillId::StandFirm);
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!((e.p[STARTING_SQUARE], e.p[STAND_FIRM]), (0, 0));
            assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 5));
            let mut out = Vec::new();
            while let Some(p) = fx.published(out.len()) {
                out.push((p.key, p.v));
            }
            assert_eq!(out[0], (first, 0));
            let tail = vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::BallKnockedLoose, 0),
                (ParamKey::CatchScatterThrowInModeCleared, 0),
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
            ];
            assert_eq!(out[out.len() - 5..], tail[..]);
            assert_eq!(out.len(), if bit == BIT_ROOTED { 5 } else { 6 });
        }
    }

    /// `crowd_push_removes_defender_and_publishes_injury_result`,
    /// `crowd_push_with_ball_at_defender_publishes_throw_in`,
    /// `an_own_player_pushed_into_the_crowd_ends_the_turn_with_or_without_the_ball`, and the
    /// Fan Interaction variant.
    #[test]
    fn a_push_into_the_crowd() {
        use crate::injury::{kind, Injury};
        use crate::enums::ApothecaryMode;
        // (the defender's slot, the ball under him, fan interaction of the playing team)
        for (def, ball, fans) in [(DEF, false, false), (DEF, true, false), (DEF, false, true), (2, false, true), (2, true, false)] {
            let mut c = game();
            c.pos.g.defender = def;
            c.pos.board.remove_coord(DEF);
            c.pos.board.set_coord(def, Coord::new(6, 0));
            c.pos.board.set_state(def, PState(STANDING | BIT_ACTIVE));
            c.pos.g.fan_interaction = [fans, false];
            if ball {
                c.pos.g.ball = Coord::new(6, 0);
            }
            let mut e = step();
            e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let mut out = Vec::new();
            while let Some(p) = fx.published(out.len()) {
                out.push((p.key, p.v));
            }
            // Two injury dice at least; no armour roll.
            assert!(c.dice.calls >= 2);
            let injury = Injury::unpack(out[0].1).unwrap();
            assert_eq!(out[0].0, ParamKey::InjuryResult);
            assert_eq!((injury.defender, injury.mode, injury.kind, injury.armor_broken), (def, ApothecaryMode::CrowdPush, kind::CROWD_PUSH, true));
            assert_eq!(injury.attacker, if fans && def == DEF { ATT } else { NO_SLOT });
            assert!(injury.base != crate::pstate::STUNNED && injury.base != crate::pstate::PRONE);
            let mut want = Vec::new();
            if ball {
                want.push((ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1));
                want.push((ParamKey::ThrowInCoordinate, Coord::new(6, 0).pack() as i32));
            }
            if def != DEF {
                want.push((ParamKey::EndTurn, 1));
            }
            want.push((ParamKey::DefenderPushed, 1));
            want.push((ParamKey::StartingPushbackSquare, 0));
            assert_eq!(out[1..], want[..]);
            assert_eq!((c.pos.board.coord(def), e.p[STARTING_SQUARE]), (Coord::NONE, 0));
            assert_eq!(c.pos.g.ball.is_some(), false);
            c.pos.board.check().unwrap();
        }
        // A Ball & Chain defender (m37: held, `injury::handle_crowd_push`): the crowd's injury
        // roll as for anyone.
        let mut c = game();
        c.pos.board.set_coord(DEF, Coord::new(6, 0));
        with_skill(&mut c, DEF, SkillId::BallAndChain);
        let mut e = step();
        e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
        assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Next);
        assert!(c.dice.calls >= 2);
        assert_eq!(c.pos.board.coord(DEF), Coord::NONE);
    }

    /// eye_gouge_behaviour.rs: `main_defender_with_gouge_property_gets_gouged_and_reports`,
    /// `no_eye_gouge_property_returns_false`; the hook runs after a Stand Firm that did not end
    /// the hooks.
    #[test]
    fn eye_gouge_marks_the_defender() {
        let gouged = |c: &Ctx<SeededDice>| c.pos.board.state(DEF).unwrap().is_eye_gouged();
        let mut c = game();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(!gouged(&c));
        with_skill(&mut c, ATT, SkillId::EyeGouge);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(gouged(&c));
        assert_eq!(e, step());
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // Stand Firm: asked first; used, the hooks end before Eye Gouge; declined, it marks.
        let mut c = game();
        with_skill(&mut c, ATT, SkillId::EyeGouge);
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(!gouged(&c));
        assert_eq!(answer(&mut c, &mut e.clone(), true).0, Flow::Next);
        assert!(!gouged(&c));
        assert_eq!(answer(&mut c, &mut e, false).0, Flow::Continue);
        assert!(gouged(&c));
    }

    /// grab_behaviour.rs: `grab_with_free_pushback_squares_auto_grabs`,
    /// `grab_clears_starting_square_when_applied`,
    /// `grab_with_occupied_pushback_square_parks_the_offer`,
    /// `a_blitz_never_grabs_at_either_revision`; the declined answer, the conflicting
    /// property and the crowd from the hook's conditions; sidestep_behaviour.rs: Grab cancels
    /// Side Step.
    #[test]
    fn grab_gives_the_attacker_the_squares_around_the_defender() {
        let grabber = || {
            let mut c = game();
            with_skill(&mut c, ATT, SkillId::Grab);
            c
        };
        // The regular squares are free: used without a question; any free square around the
        // defender takes the push.
        let mut c = grabber();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (0, 0, PH_OPEN));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 4));
        assert_eq!((flow, c.pos.board.coord(DEF)), (Flow::Next, Coord::new(6, 4)));
        assert_eq!(out[0], (ParamKey::DefenderPushed, 1));
        // An occupied square is not offered.
        let mut c = grabber();
        place(&mut c, 41, 6, 4);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(6, 4)).0, Flow::Unported);
        // A blitz is no block action (and without the option Grab does not cancel Side Step).
        let mut c = grabber();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        with_skill(&mut c, DEF, SkillId::Sidestep);
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Continue);
        assert_eq!(e.p[SIDE_STEP], answer_word(DEF, true));
        // In a block Grab cancels Side Step.
        let mut c = grabber();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!((e.p[STARTING_SQUARE], e.p[SIDE_STEP], e.phase), (0, 0, PH_OPEN));
        // A Frenzy attacker cannot grab: the regular wait, and Side Step is asked.
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Grab);
        skills.insert(SkillId::Frenzy);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        // Three occupied squares: the attacker is asked.
        let chain = || {
            let mut c = grabber();
            place(&mut c, 41, 7, 4);
            place(&mut c, 42, 7, 5);
            place(&mut c, 43, 7, 6);
            c
        };
        let mut c = chain();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Continue, vec![]));
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (0, 0, PH_OPEN));
        assert_eq!(push(&mut c, &mut e, Coord::new(6, 6)).0, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 6));
        // Declined: the answer stays, and the chain push follows.
        let mut c = chain();
        let mut e = step();
        assert_eq!(answer(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (step().p[STARTING_SQUARE], 1, 0));
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)).0, Flow::Next);
        // No square behind the defender: asked; declined, he goes into the crowd.
        let crowd = || {
            let mut c = grabber();
            c.pos.board.set_coord(ATT, Coord::new(6, 1));
            c.pos.board.set_coord(DEF, Coord::new(6, 0));
            let mut e = step();
            e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
            (c, e)
        };
        let (mut c, mut e) = crowd();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out[0].0, c.pos.board.coord(DEF)), (Flow::Next, ParamKey::InjuryResult, Coord::NONE));
        let (mut c, mut e) = crowd();
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Continue, vec![]));
        assert_eq!(push(&mut c, &mut e, Coord::new(5, 0)).0, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(5, 0));
    }

    /// A command with the step's continuation entries carried from the call before, as the
    /// machine carries them (`Fx::conts`).
    fn push_held(c: &mut Ctx<SeededDice>, e: &mut Entry, conts: &mut Vec<Entry>, a: Action) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        fx.set_conts(conts);
        let flow = if a.kind == 0 { start(c, e, &mut fx) } else { command(c, e, &a, &mut fx) };
        *conts = fx.conts().to_vec();
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// (m37 r14) step_pushback.rs :277-308, :544-568 with a chain of seven pushes down a
    /// corridor three players wide: the pushes past [`CHAIN_MAX`] go into the continuation
    /// entry, the stack is emptied last push first, and the bridge finds the whole chain.
    #[test]
    fn a_chain_longer_than_the_entry_holds() {
        let mut c = game();
        let mut s = 41;
        for x in 7..=13 {
            for y in 4..=6 {
                place(&mut c, s, x, y);
                s += 1;
            }
        }
        let mut e = step();
        let mut conts = Vec::new();
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(0, 0, 0)).0, Flow::Continue);
        for x in 7..=13 {
            let (flow, out) = push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(x, 5).pack(), 0));
            assert_eq!((flow, out), (Flow::Continue, vec![]), "x {x}");
            let h = Held::of(&conts);
            assert_eq!(chain_count(&e, &h), (x - 6) as usize);
            assert_eq!(h.chain.is_some(), x - 6 > CHAIN_MAX as i8);
            assert_eq!(waiting_player(&c.pos, &e, &h), Some((c.pos.board.player_at(Coord::new(x, 5)), Coord::new(x, 5))));
        }
        let h = Held::of(&conts);
        assert_eq!(chain_of(&e, &h).n, 7);
        assert!(chain_of(&e, &h).dirs[..7].iter().all(|d| *d == Dir::East as u8));
        // The bridge's search from the position finds this one stack.
        let mut found = [Chain::EMPTY; 4];
        assert_eq!(chains_full(&c.pos, Coord::new(13, 5), Some(Dir::East), &mut found), 1);
        assert_eq!(found[0], chain_of(&e, &h));
        let (mut e2, mut h2) = (e, Held::NONE);
        e2.p[CHAIN] = 0;
        assert!(load_chain(&mut e2, &mut h2, &found[0]));
        assert_eq!((e2, h2), (e, h));
        // The push onto the free square: every player one square east, the last pushed first.
        let movers: Vec<Slot> = (6..=13).map(|x| c.pos.board.player_at(Coord::new(x, 5))).collect();
        let (flow, out) = push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(14, 5).pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert!(conts.is_empty() || Held::of(&conts).chain.is_none());
        for (i, m) in movers.iter().enumerate() {
            assert_eq!(c.pos.board.coord(*m), Coord::new(7 + i as i8, 5));
        }
        let entering: Vec<i32> = out.iter().filter(|(k, _)| *k == ParamKey::PlayerEnteringSquare).map(|(_, v)| *v).collect();
        assert_eq!(entering, movers.iter().rev().map(|m| *m as i32).collect::<Vec<_>>());
        c.pos.board.check().unwrap();
    }

    /// (m37 r14) stand_firm_behaviour.rs: each player the chain reaches is asked Stand Firm;
    /// the third answer goes into the continuation entry by chain position, and the map is
    /// whole (`answer`). The bridge's load of the engine's map gives the same words.
    #[test]
    fn a_third_answer_is_held() {
        let mut c = game();
        for (s, x, y) in [(41, 7, 4), (42, 7, 5), (43, 7, 6), (44, 8, 4), (45, 8, 5), (46, 8, 6)] {
            place(&mut c, s, x, y);
        }
        for s in [DEF, 42, 45] {
            with_skill(&mut c, s, SkillId::StandFirm);
        }
        let mut e = step();
        let mut conts = Vec::new();
        let no = Action::new(act::USE_SKILL, 0, 0);
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(0, 0, 0)).0, Flow::Continue);
        assert_eq!(push_held(&mut c, &mut e, &mut conts, no).0, Flow::Continue);
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0)).0, Flow::Continue);
        assert_eq!(push_held(&mut c, &mut e, &mut conts, no).0, Flow::Continue);
        assert!(Held::of(&conts).answers.is_none());
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(8, 5).pack(), 0)).0, Flow::Continue);
        // Asked again: the third player has not answered.
        let mut probe = e;
        assert_eq!(hooks(&c.pos, &mut probe, &mut Held::of(&conts)), Outcome::AskStandFirm);
        assert_eq!(push_held(&mut c, &mut e, &mut conts, no).0, Flow::Continue);
        let h = Held::of(&conts);
        assert!(h.answers.is_some());
        for (s, at) in [(DEF, 0), (42, 1), (45, 2)] {
            assert_eq!(super::answer(&e, &h, STAND_FIRM, s, at), Some(false), "{s}");
        }
        assert_eq!(answer_of(e.p[STAND_FIRM], 45), None);
        let mut probe = e;
        assert_eq!(hooks(&c.pos, &mut probe, &mut h.clone()), Outcome::Regular);
        // The bridge's load of the whole map.
        let (mut e2, mut h2) = (e, Held { chain: h.chain, answers: None });
        assert!(load_answers(&mut e2, &mut h2, STAND_FIRM, &[(45, false), (DEF, false), (42, false)], &[2, 0, 1]));
        assert_eq!((e2, h2), (e, h));
        // The push ends the chain; the answers go with the step.
        let (flow, _) = push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(9, 5).pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(45), Coord::new(9, 5));
    }

    /// (m37 r14) step_pushback.rs :317-337 (`state.defender = fieldModel.getPlayer(
    /// defenderCoordinate)`): in a multiple block the other target's chain may have pushed
    /// another player onto this target's square; he is the one pushed, his square is the
    /// chain's root.
    #[test]
    fn the_player_on_the_starting_square_is_pushed() {
        let mut c = game();
        // The game's defender stands elsewhere; player 41 stands on the starting square.
        c.pos.board.set_coord(DEF, Coord::new(10, 10));
        place(&mut c, 41, 6, 5);
        let mut e = step();
        let mut conts = Vec::new();
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(0, 0, 0)).0, Flow::Continue);
        assert_eq!(waiting_player(&c.pos, &e, &Held::NONE), Some((41, Coord::new(6, 5))));
        let (flow, out) = push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(41), c.pos.board.coord(DEF)), (Coord::new(7, 5), Coord::new(10, 10)));
        assert_eq!(out[2], (ParamKey::PlayerEnteringSquare, 41));
        // A chain from that square holds its root. (m37 r19: class a, debug-asserted in
        // `hold_root`: the engine starts every push on the defender's square; kept as
        // documentation of the representation, run without debug assertions.)
        let mut c = game();
        c.pos.board.set_coord(DEF, Coord::new(10, 10));
        place(&mut c, 41, 6, 5);
        for (s, x, y) in [(42, 7, 4), (43, 7, 5), (44, 7, 6)] {
            place(&mut c, s, x, y);
        }
        let mut e = step();
        let mut conts = Vec::new();
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(0, 0, 0)).0, Flow::Continue);
        if cfg!(debug_assertions) {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0))
            }));
            assert!(r.is_err(), "hold_root's class-a assert");
            return;
        }
        assert_eq!(push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(7, 5).pack(), 0)).0, Flow::Continue);
        let h = Held::of(&conts);
        assert_eq!(h.chain.map(|c| c.p[C_ROOT]), Some(Coord::new(6, 5).index() as i16 + 1));
        assert_eq!(waiting_player(&c.pos, &e, &h), Some((43, Coord::new(7, 5))));
        let (flow, _) = push_held(&mut c, &mut e, &mut conts, Action::new(act::PUSH_TO, Coord::new(8, 5).pack(), 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(43), c.pos.board.coord(41), c.pos.board.coord(DEF)), (Coord::new(8, 5), Coord::new(7, 5), Coord::new(10, 10)));
    }

    /// (m37 r14) The machine carries the continuation entries across the wait: on top of the
    /// stack while the step waits, taken off when it runs, dropped when it ends; a published
    /// parameter never reaches them.
    #[test]
    fn the_machine_carries_the_continuation() {
        use crate::machine::Machine;
        use crate::rules::Bb25;
        let mut c = game();
        let mut s = 41;
        for x in 7..=12 {
            for y in 4..=6 {
                place(&mut c, s, x, y);
                s += 1;
            }
        }
        let mut m: Machine<Action> = Machine::at_decision(crate::stack::Stack::new(), step());
        let mut fx = Box::new(Fx::new());
        for x in 7..=12 {
            let h = m.apply::<Bb25<SeededDice>>(&mut c, Action::new(act::PUSH_TO, Coord::new(x, 5).pack(), 0), &mut fx);
            assert_eq!(h, crate::machine::Halt::Decision);
            let want = if x - 6 > CHAIN_MAX as i8 { 1 } else { 0 };
            assert_eq!(m.stack.len(), want, "x {x}");
            assert!(m.stack.entries().iter().all(|t| t.flags & crate::stack::F_CONT != 0), "x {x}: only the continuation entry");
            let held = Held::of_stack(&m.stack);
            assert_eq!(chain_count(m.current().unwrap(), &held), (x - 6) as usize);
        }
        let h = m.apply::<Bb25<SeededDice>>(&mut c, Action::new(act::PUSH_TO, Coord::new(13, 5).pack(), 0), &mut fx);
        assert_eq!(h, crate::machine::Halt::Empty);
        assert_eq!(m.stack.len(), 0);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(7, 5));
    }

    /// The hooks and the chain branches that are unported change nothing.
    #[test]
    fn the_unported_branches_change_nothing() {
        // A push onto an occupied square.
        let mut c = game();
        place(&mut c, 41, 7, 5);
        let mut e = step();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Unported, vec![]));
        assert_eq!((c.pos.board.coord(DEF), e), (Coord::new(6, 5), step()));
        // (A locked starting square with no chain push is class a since m37 r14: debug-asserted
        // in `hooks`.)
        // (Another player on the starting square is ported since m37 r14:
        // `the_player_on_the_starting_square_is_pushed`.)
        // The hooks. (A rooted and chomped defender is ported since m37 r11:
        // `a_rooted_or_chomped_defender_is_not_pushed`. A hook's property without its skill is
        // class a since m37 r13: `the_hooks_skills_and_their_properties_go_together`.)
        // A skill answer with no question open; a push after a side step this machine did
        // not make itself.
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Unported);
        let mut e = step();
        e.p[STARTING_SQUARE] = 0;
        e.p[SIDE_STEP] = answer_word(DEF, true);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Unported);
    }

    /// (m37 r12) stand_firm_behaviour.rs :88 / sidestep_behaviour.rs :95: without an old
    /// defender state the defender counts as having tackle zones, so Stand Firm is asked.
    /// step_pushback.rs :313, :587-589: without a starting square no hook runs and the step
    /// waits as it is.
    #[test]
    fn no_old_state_has_tackle_zones_and_no_square_waits() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = 0;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(hooks(&c.pos, &mut e.clone(), &mut Held::default()), Outcome::AskStandFirm);
        let mut c = game();
        let mut e = step();
        e.p[STARTING_SQUARE] = 0;
        let before = (c.pos.board.coord(DEF), c.pos.board.state(DEF), e);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!((c.pos.board.coord(DEF), c.pos.board.state(DEF), e), before);
    }

    fn with_skill(c: &mut Ctx<SeededDice>, slot: Slot, id: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[slot as usize].set_skills(skills);
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, yes: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, yes as i16, 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// stand_firm_behaviour.rs: `stand_firm_not_decided_parks_the_offer`,
    /// `stand_firm_accepted_cancels_push`, `stand_firm_declined_returns_false`,
    /// `stand_firm_with_no_tacklezone_auto_declines`; the Juggernaut blitz.
    #[test]
    fn stand_firm_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: no push, the follow-up is called off, the defender stays.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::BallKnockedLoose, 0),
                (ParamKey::CatchScatterThrowInModeCleared, 0),
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
            ]
        );
        assert_eq!((e.p[STAND_FIRM], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 5));
        // Declined: the regular wait, then the push.
        let mut e = step();
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: declined without a question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        // A blitzing Juggernaut cancels it; a blocking one does not.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        with_skill(&mut c, ATT, SkillId::Juggernaut);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], 0);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
    }

    /// sidestep_behaviour.rs: `an_undecided_sidestep_asks_instead_of_deciding`,
    /// `side_step_accepted_clears_starting_square`, `side_step_declined_in_map_returns_false`,
    /// `side_step_with_no_free_square_returns_false`.
    #[test]
    fn side_step_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: the step waits without a starting square; any free square takes the push.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 4));
        assert_eq!(out[0], (ParamKey::DefenderPushed, 1));
        // Declined: the regular wait.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let (flow, _) = answer(&mut c, &mut e, false);
        assert_eq!(flow, Flow::Continue);
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, false), step().p[STARTING_SQUARE]));
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: no question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Unported);
    }

    /// `set_parameter_old_defender_state_accepted`, `set_parameter_starting_pushback_square_
    /// accepted`, `set_parameter_unrecognised_returns_false`.
    #[test]
    fn the_parameters_are_stored() {
        let e = step();
        assert_eq!(e.p[..2], [state_word((STANDING | BIT_ACTIVE) as i32).unwrap(), square_word(Coord::new(6, 5), Dir::East, true, false, false)]);
        let mut e = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, step());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: 0 }), Recv::Pass);
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: -1 }), Recv::Unknown);
    }
}
