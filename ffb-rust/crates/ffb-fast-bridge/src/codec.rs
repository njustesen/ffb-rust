//! Positions and player tables as bytes, field by field: what the differential cache
//! (`cache.rs`) keeps of a converted position.
//!
//! Every field is written as its value (integers little-endian, a bool as 0 / 1, an enum as its
//! discriminant, an `Option` as a tag and the value or a fixed filler), never as the memory of
//! the value: no padding byte is read, the bytes are the same in every run and every build, and
//! no `unsafe` is needed. Every position of a build has the same length, so `cache.rs` can write
//! it as the xor from the position before it (mostly zeros). The move squares are written in
//! coordinate order: the order the conversion adds them in is the engine's hash-map order,
//! another in every run, and nothing reads it.
//!
//! Staying in step with the fast core's types:
//! - a struct whose fields are all public is written and read by [`fields!`], from one list of
//!   its fields, as an exhaustive pattern and a struct literal: a field added to the struct and
//!   not to the list fails the build;
//! - a type with private fields (`Board`, `MoveSquares`, `Overlay`, `PlayerData`) is written
//!   through its public reads and read back through its public writes (the ones
//!   `convert::position_of` builds it with): a field added there is caught when a recording is
//!   made (`Recorder::view` decodes every position it writes and compares it with the original:
//!   `==` where the type has it, `convert::diff` and `Board::check` for the board, the bytes of
//!   the decoded position), and by the size test below.
//!
//! The players' reference of a position is not written: the table is kept apart
//! ([`table_bytes`]), and the board's tie-break order comes from the slot map
//! (`SlotMap::id_rank`, as `position_of` takes it).
//!
//! (m38) The format version. Both [`position_bytes`] and [`table_bytes`] begin with the four
//! bytes of [`FORMAT`]: the magic `FFC` and the version byte [`FORMAT_VERSION`]. A buffer that
//! does not begin with them (written by an earlier codec, an m37 recording's position had no
//! header at all, or by a later one) is refused as [`CodecError::Version`] before a field is
//! read, so a saved state of another format is an error, never a wrong read.
//!
//! Bump rule: raise [`FORMAT_VERSION`] by one on ANY change of what these bytes hold or of
//! their order: a field added, removed, retyped or moved in `Position`, `Players` (its
//! position-owned part: raise cells and slots, base forms, zap entries, grants, temporaries),
//! `Table` / `Raise` / `PlayerData`, or the form keys (`Players::base_desc`, `put_desc`,
//! `DESC_ESC`, the meaning of a form number). The version is also hashed into
//! `cache::conv_key`, so a recording made with another version is reconverted, not misread.
//! (The conversion key covers this file's text as well; the version is what a reader checks.)

use ffb_fast::board::{Board, Slot, NO_SLOT, SLOTS};
use ffb_fast::enums::{GameStatus, LeaderState, PlayerAction, TurnMode, Weather};
use ffb_fast::geom::Coord;
use ffb_fast::players::{Hires, Players, Raise, Table, TableX};
use ffb_fast::props::PropSet;
use ffb_fast::pstate::PState;
use ffb_fast::state::{
    Acting, MoveSq, MoveSquares, OvEntry, Overlay, PassBlockSave, PlayerData, Position, Pregame, Scalars, SkillSet, TargetSel,
    TurnData, UsedSet,
};

/// The codec's format version (see the module doc for the bump rule).
pub(crate) const FORMAT_VERSION: u8 = 1;

/// The header every position and table buffer begins with: the magic and [`FORMAT_VERSION`].
pub(crate) const FORMAT: [u8; 4] = [b'F', b'F', b'C', FORMAT_VERSION];

/// Why bytes did not decode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum CodecError {
    /// The buffer does not begin with this build's [`FORMAT`]: written by another codec
    /// version (`found`: the version byte after the magic), or by one without a header
    /// (`found` `None`: no magic, an m37 recording or a cut buffer).
    Version { found: Option<u8> },
    /// The header matched, the fields did not (cut short, a value out of range, bytes after).
    Bad(String),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::Version { found: Some(v) } => {
                write!(f, "codec format version {v}, this build reads {FORMAT_VERSION}")
            }
            CodecError::Version { found: None } => write!(f, "no codec format header (an older or foreign buffer)"),
            CodecError::Bad(s) => f.write_str(s),
        }
    }
}

impl From<String> for CodecError {
    fn from(s: String) -> CodecError {
        CodecError::Bad(s)
    }
}

impl From<CodecError> for String {
    fn from(e: CodecError) -> String {
        e.to_string()
    }
}

/// The header check: the rest of the buffer after [`FORMAT`], or the version error.
fn after_header(b: &[u8]) -> Result<&[u8], CodecError> {
    match b.get(..FORMAT.len()) {
        Some(h) if h == FORMAT => Ok(&b[FORMAT.len()..]),
        Some(h) if h[..3] == FORMAT[..3] => Err(CodecError::Version { found: Some(h[3]) }),
        _ => Err(CodecError::Version { found: None }),
    }
}

/// Bytes being read.
pub(crate) struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn new(b: &'a [u8]) -> In<'a> {
        In { b, at: 0 }
    }

    #[inline]
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let s = self.b.get(self.at..self.at + N).ok_or("position bytes end early")?;
        self.at += N;
        Ok(s.try_into().expect("N bytes"))
    }

    fn end(&self) -> Result<(), String> {
        if self.at == self.b.len() {
            Ok(())
        } else {
            Err("bytes after the position".into())
        }
    }
}

/// A value written as its fields.
pub(crate) trait Code: Sized {
    fn put(&self, o: &mut Vec<u8>);
    fn get(i: &mut In<'_>) -> Result<Self, String>;
}

/// The value written in place of a missing one (`None`), so every encoding of a type has the
/// same length.
pub(crate) trait Fill {
    const FILL: Self;
}

macro_rules! ints {
    ($($t:ty),*) => {$(
        impl Code for $t {
            #[inline]
            fn put(&self, o: &mut Vec<u8>) {
                o.extend_from_slice(&self.to_le_bytes());
            }
            #[inline]
            fn get(i: &mut In<'_>) -> Result<Self, String> {
                Ok(<$t>::from_le_bytes(i.take()?))
            }
        }
        impl Fill for $t {
            const FILL: Self = 0;
        }
    )*};
}
ints!(u8, i8, u16, i16, u32, i32, u64);

impl Code for bool {
    #[inline]
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self as u8);
    }
    #[inline]
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        match i.take::<1>()?[0] {
            0 => Ok(false),
            1 => Ok(true),
            n => Err(format!("bad bool {n}")),
        }
    }
}

impl Fill for bool {
    const FILL: Self = false;
}

macro_rules! enums {
    ($($t:ident),*) => {$(
        impl Code for $t {
            #[inline]
            fn put(&self, o: &mut Vec<u8>) {
                o.push(*self as u8);
            }
            #[inline]
            fn get(i: &mut In<'_>) -> Result<Self, String> {
                let n = i.take::<1>()?[0];
                $t::ALL.get(n as usize).copied().ok_or_else(|| format!("bad {} {n}", stringify!($t)))
            }
        }
        impl Fill for $t {
            const FILL: Self = $t::ALL[0];
        }
    )*};
}
enums!(GameStatus, LeaderState, PlayerAction, TurnMode, Weather);

impl<T: Code + Fill + Copy, const N: usize> Code for [T; N] {
    #[inline]
    fn put(&self, o: &mut Vec<u8>) {
        for v in self {
            v.put(o);
        }
    }
    #[inline]
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        let mut a = [T::FILL; N];
        for v in a.iter_mut() {
            *v = T::get(i)?;
        }
        Ok(a)
    }
}

impl<T: Code + Fill + Copy, const N: usize> Fill for [T; N] {
    const FILL: Self = [T::FILL; N];
}

impl<T: Code + Fill> Code for Option<T> {
    #[inline]
    fn put(&self, o: &mut Vec<u8>) {
        match self {
            Some(v) => {
                o.push(1);
                v.put(o);
            }
            None => {
                o.push(0);
                T::FILL.put(o);
            }
        }
    }
    #[inline]
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        let some = bool::get(i)?;
        let v = T::get(i)?;
        Ok(some.then_some(v))
    }
}

/// A struct with public fields only, from the list of its fields: an exhaustive pattern
/// (`put`) and a struct literal (`get`), so a field missing from the list fails the build.
macro_rules! fields {
    ($t:ident { $($f:ident),* $(,)? }) => {
        impl Code for $t {
            #[inline]
            fn put(&self, o: &mut Vec<u8>) {
                let $t { $($f),* } = self;
                $( $f.put(o); )*
            }
            #[inline]
            fn get(i: &mut In<'_>) -> Result<Self, String> {
                Ok($t { $($f: Code::get(i)?),* })
            }
        }
    };
}

/// A one-field tuple struct with a public field.
macro_rules! newtype {
    ($($t:ident = $fill:expr),*) => {$(
        impl Code for $t {
            #[inline]
            fn put(&self, o: &mut Vec<u8>) {
                let $t(v) = self;
                v.put(o);
            }
            #[inline]
            fn get(i: &mut In<'_>) -> Result<Self, String> {
                Ok($t(Code::get(i)?))
            }
        }
        impl Fill for $t {
            const FILL: Self = $fill;
        }
    )*};
}
newtype!(SkillSet = SkillSet::EMPTY, UsedSet = UsedSet::EMPTY, PropSet = PropSet::EMPTY, PState = PState(0));

fields!(Coord { x, y });
impl Fill for Coord {
    const FILL: Self = Coord::NONE;
}

fields!(MoveSq { c, dodge, gfi });
impl Fill for MoveSq {
    const FILL: Self = MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 };
}

fields!(OvEntry { slot, kind, value });
impl Fill for OvEntry {
    const FILL: Self = OvEntry { slot: NO_SLOT, kind: 0, value: 0 };
}

fields!(TurnData {
    turn_nr,
    rerolls,
    single_use_rerolls,
    rerolls_brilliant_coaching_one_drive,
    reroll_show_star_one_drive,
    rerolls_pump_up_the_crowd_one_drive,
    apothecaries,
    wandering_apothecaries,
    plague_doctors,
    leader_state,
    flags,
    acted,
    inducements,
    blitzing,
    chefs,
    bribes,
    bribes_used,
    argue_bonus,
    bribery_left,
    add_cheerleaders,
    add_coaches,
    cheering_fans_block_assist,
    ko_recovery_bonus,
    wizards,
    rocks,
    biased_refs,
    mortuary_left,
    plague_regen_left,
    pastries_left,
});
impl Fill for TurnData {
    const FILL: Self = TurnData::BLANK;
}

fields!(Acting { slot, action, current_move, strength, old_state, flags, used_skills, wisdom_target });
impl Fill for Acting {
    const FILL: Self = Acting::NONE;
}

fields!(PassBlockSave { states, home, old_acting_state, old_acting, old_defender, old_target });

fields!(TargetSel { status, selected, committed, old_state, used_skills });
impl Fill for TargetSel {
    const FILL: Self = TargetSel::NEW;
}

fields!(Raise { cands, frogs, held, n, missing, slot, hires, zap_plain, temps, jump });

fields!(Hires { held, n, kind, key, name, cost, trainable, data, hireable, merc_skill_cost, both, trainable_slots, kind_slots, name_slots, rookies_held, rookie_n, rookie, rookie_trainable, merc_drop, merc_keep, categories_slots, categories, rookie_categories });

fields!(Pregame { team_value, treasury, petty_cash_from_tv_diff, min_inducement_cost, free_cash, prayers_cost, flags, costs });

fields!(Scalars {
    status,
    turn_mode,
    turn_mode_null,
    last_turn_mode,
    half,
    home_playing,
    home_first_offense,
    setup_offense,
    defender,
    defender_action,
    thrower,
    thrower_action,
    pass_coordinate,
    last_defender,
    timeout_enforced,
    concession_possible,
    conceded_legally,
    stalling,
    home_additional_assists,
    away_additional_assists,
    score,
    penalty_score,
    weather,
    ball,
    ball_moving,
    ball_in_play,
    out_of_bounds,
    options,
    moles,
    max_players_on_field,
    max_players_in_wide_zone,
    min_players_on_los,
    swoop_distance,
    team_players,
    raised,
    kicking_swarmers,
    swarming_team,
    leaders,
    fan_factor,
    cheerleaders,
    assistant_coaches,
    team_rerolls,
    team_apothecaries,
    extra_rerolls,
    extra_apothecaries,
    extra_plague_doctors,
    end_unheld,
    mvp_nominations,
    mvp_ineligible,
    drive_end_unheld,
    foul_unheld,
    fouling_frenzy,
    under_scrutiny,
    chainsaw_turnover,
    friends_with_ref,
    fan_interaction,
    zapped,
    argue_unheld,
    secret_weapon_used,
    masters_of_undeath,
    trap_doors,
    pass_skill_used,
    pass_result,
    interceptor,
    interceptor_chosen,
    using_blast_it,
    pass_old_turn_mode,
    original_bombardier,
    throw_two_bombs,
    allow_move_after_bomb,
    bomb,
    bomb_moving,
    shadowers,
    shadow_counts,
    named_re_roll,
    modified,
    overlay,
    pregame,
});

/// The used entries and the count, then the unused entries as fillers (read back through
/// `add`, which keeps the order the entries already stand in).
impl Code for Overlay {
    fn put(&self, o: &mut Vec<u8>) {
        let e = self.entries();
        (e.len() as u8).put(o);
        for k in 0..Overlay::CAP {
            e.get(k).copied().unwrap_or(OvEntry::FILL).put(o);
        }
    }
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        let n = u8::get(i)? as usize;
        let e: [OvEntry; Overlay::CAP] = Code::get(i)?;
        if n > Overlay::CAP {
            return Err("overlay above its capacity".into());
        }
        let mut v = Overlay::EMPTY;
        for x in &e[..n] {
            if !v.add(x.slot, x.kind, x.value) {
                return Err("overlay above its capacity".into());
            }
        }
        if v.entries() != &e[..n] {
            return Err("overlay entries out of order".into());
        }
        Ok(v)
    }
}

/// As [`Overlay`], in coordinate order (`MoveSquares::sorted`, the form the comparison reads),
/// read back through `replace`. The engine keys its move squares by coordinate in a map whose
/// order changes from run to run (so does the order `convert::position_of` adds them in); no
/// rule reads the order.
impl Code for MoveSquares {
    fn put(&self, o: &mut Vec<u8>) {
        let n = self.as_slice().len();
        (n as u8).put(o);
        let sorted = self.sorted();
        for (k, m) in sorted.iter().enumerate() {
            if k < n { *m } else { MoveSq::FILL }.put(o);
        }
    }
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        let n = u8::get(i)? as usize;
        let sq: [MoveSq; MoveSquares::CAP] = Code::get(i)?;
        if n > MoveSquares::CAP {
            return Err("move squares above their capacity".into());
        }
        let mut v = MoveSquares::EMPTY;
        v.replace(&sq[..n]);
        Ok(v)
    }
}

/// The public fields, then the skills and the temporary properties (the properties of both
/// are derived by `PlayerData::new`).
impl Code for PlayerData {
    fn put(&self, o: &mut Vec<u8>) {
        let PlayerData {
            stats,
            base_agility,
            base_strength,
            wisdom_granted,
            mighty_blow,
            blood_lust,
            lineman,
            loner,
            niggling,
            get_even,
            hates,
            hatred,
            keywords,
            animosity,
            animosity_all,
            can_pass,
            thrall,
            star,
            weapon_penalty,
            tandem,
            ..
        } = self;
        stats.put(o);
        self.skills().put(o);
        self.temp_props().put(o);
        base_agility.put(o);
        base_strength.put(o);
        wisdom_granted.put(o);
        mighty_blow.put(o);
        blood_lust.put(o);
        lineman.put(o);
        loner.put(o);
        niggling.put(o);
        get_even.put(o);
        hates.put(o);
        hatred.put(o);
        keywords.put(o);
        animosity.put(o);
        animosity_all.put(o);
        can_pass.put(o);
        thrall.put(o);
        star.put(o);
        weapon_penalty.put(o);
        tandem.put(o);
    }
    fn get(i: &mut In<'_>) -> Result<Self, String> {
        let stats = Code::get(i)?;
        let skills = Code::get(i)?;
        let temp_props = Code::get(i)?;
        let mut p = PlayerData::new(stats, skills, temp_props);
        p.base_agility = Code::get(i)?;
        p.base_strength = Code::get(i)?;
        p.wisdom_granted = Code::get(i)?;
        p.mighty_blow = Code::get(i)?;
        p.blood_lust = Code::get(i)?;
        p.lineman = Code::get(i)?;
        p.loner = Code::get(i)?;
        p.niggling = Code::get(i)?;
        p.get_even = Code::get(i)?;
        p.hates = Code::get(i)?;
        p.hatred = Code::get(i)?;
        p.keywords = Code::get(i)?;
        p.animosity = Code::get(i)?;
        p.animosity_all = Code::get(i)?;
        p.can_pass = Code::get(i)?;
        p.thrall = Code::get(i)?;
        p.star = Code::get(i)?;
        p.weapon_penalty = Code::get(i)?;
        p.tandem = Code::get(i)?;
        Ok(p)
    }
}

impl Fill for PlayerData {
    const FILL: Self = PlayerData::EMPTY;
}

/// Per slot what `Board::load` takes (coordinate, state, arrival stamp), then the arrival
/// counter, then the chomps (`CHOMPS` words, the unused ones `NO_CHOMP`: every position has the
/// same length): the board is built again as `convert::position_of` builds it.
fn put_board(b: &Board, o: &mut Vec<u8>) {
    for s in 0..SLOTS as Slot {
        b.coord(s).put(o);
        b.state(s).put(o);
        b.arrival(s).put(o);
    }
    b.arrival_counter().put(o);
    for k in 0..ffb_fast::board::CHOMPS {
        b.chomps().get(k).copied().unwrap_or(ffb_fast::board::NO_CHOMP).put(o);
    }
}

fn get_board(i: &mut In<'_>, rank: &[u8; SLOTS]) -> Result<Board, String> {
    let mut b = Board::new(*rank);
    for s in 0..SLOTS as Slot {
        let c = Coord::get(i)?;
        let state = Option::<PState>::get(i)?;
        let arrival = u32::get(i)?;
        b.load(s, c, state, arrival);
    }
    b.load_done(u32::get(i)?);
    for _ in 0..ffb_fast::board::CHOMPS {
        let p = u16::get(i)?;
        if p == ffb_fast::board::NO_CHOMP {
            continue;
        }
        let (chomper, chompee) = ((p >> 8) as u8, p as u8);
        if chomper as usize >= SLOTS || chompee as usize >= SLOTS || !b.load_chomp(chomper, chompee) {
            return Err("chomps out of range".into());
        }
    }
    Ok(b)
}

/// The bytes of a position without its players (the table is kept apart).
pub(crate) fn position_bytes(p: &Position) -> Vec<u8> {
    let Position { target, folded_blitz_target, g, acting, turn, board, players: _, used, move_squares, pass_block } = p;
    let mut o = Vec::with_capacity(4096);
    o.extend_from_slice(&FORMAT);
    target.put(&mut o);
    folded_blitz_target.put(&mut o);
    g.put(&mut o);
    acting.put(&mut o);
    turn.put(&mut o);
    put_board(board, &mut o);
    used.put(&mut o);
    move_squares.put(&mut o);
    pass_block.put(&mut o);
    // (m37 r18 step 3b) The position's own part of its players: the raise cells, the form per
    // slot and the zap entries (`Players::canon`; read back checked, `Players::set_state`).
    // (Step 4) The base form per slot and the grant list (slot and skill each, `NO_SLOT`
    // none): the grants' variant forms follow from them.
    // (Step 7) The raise slots; each base form and each zap entry's as `Players::base_desc`
    // describes it ([`put_desc`]: a virtual base by its origin, never its place in the store).
    let (cell, rslot, _, zq, _) = p.players.canon();
    o.extend_from_slice(&cell);
    o.extend_from_slice(&rslot);
    for d in p.players.base_forms() {
        put_desc(d, &mut o);
    }
    o.extend_from_slice(zq);
    for d in p.players.zap_forms() {
        put_desc(d, &mut o);
    }
    for g in [p.players.grant(), p.players.wisdom()] {
        match g {
            Some(g) => o.extend_from_slice(&[g.slot, g.skill as u8]),
            None => o.extend_from_slice(&[ffb_fast::board::NO_SLOT, 0]),
        }
    }
    // (Step 5) The temporaries per slot (`Players::temps`, little-endian): their forms follow.
    for t in p.players.temps_all() {
        o.extend_from_slice(&t.to_le_bytes());
    }
    o
}

/// (m37 r18 step 7) A base form's description (`Players::base_desc`): a form of the table in one
/// byte (below [`DESC_ESC`]), a virtual base as [`DESC_ESC`] (its frog: `DESC_ESC | 2`) and its
/// origin (u16, little-endian).
fn put_desc(d: u32, o: &mut Vec<u8>) {
    use ffb_fast::players::{DESC_FROG, DESC_VIRTUAL};
    if d & DESC_VIRTUAL == 0 {
        o.push(d as u8);
    } else {
        o.push(DESC_ESC | if d & DESC_FROG != 0 { 2 } else { 0 });
        o.extend_from_slice(&(d as u16).to_le_bytes());
    }
}

/// [`put_desc`]'s escape byte: no form of a table reaches it.
const DESC_ESC: u8 = 0xF0;
const _: () = assert!(ffb_fast::players::FORMS < DESC_ESC as usize);

/// A description written by [`put_desc`] (checked by `Players::set_state`).
fn get_desc(i: &mut In) -> Result<u32, String> {
    use ffb_fast::players::{DESC_FROG, DESC_VIRTUAL};
    let [b] = i.take::<1>()?;
    match b {
        b if b < DESC_ESC => Ok(b as u32),
        DESC_ESC => Ok(DESC_VIRTUAL | u16::from_le_bytes(i.take::<2>()?) as u32),
        b if b == DESC_ESC | 2 => Ok(DESC_VIRTUAL | DESC_FROG | u16::from_le_bytes(i.take::<2>()?) as u32),
        _ => Err("a base form out of range".into()),
    }
}

/// A grant of [`position_bytes`]: `None` for `NO_SLOT` with skill 0; an error out of range.
fn grant_of_bytes([slot, skill]: [u8; 2]) -> Result<Option<ffb_fast::players::Grant>, String> {
    if slot == ffb_fast::board::NO_SLOT && skill == 0 {
        return Ok(None);
    }
    if slot as usize >= SLOTS || skill as usize >= ffb_fast::enums::SkillId::COUNT {
        return Err("a grant out of range".into());
    }
    Ok(Some(ffb_fast::players::Grant { slot, skill: ffb_fast::enums::SkillId::from_u8(skill) }))
}

/// A position from [`position_bytes`], with `table` as its players and `rank` (the slot map's
/// `id_rank`) as its board's tie-break order. A buffer of another format version is
/// [`CodecError::Version`], checked before any field is read.
pub(crate) fn position_of_bytes(b: &[u8], rank: &[u8; SLOTS], table: &'static TableX) -> Result<Position, CodecError> {
    Ok(position_fields(after_header(b)?, rank, table)?)
}

/// [`position_of_bytes`] after the header.
fn position_fields(b: &[u8], rank: &[u8; SLOTS], table: &'static TableX) -> Result<Position, String> {
    let mut i = In::new(b);
    let mut p = Position {
        target: Code::get(&mut i)?,
        folded_blitz_target: Code::get(&mut i)?,
        g: Code::get(&mut i)?,
        acting: Code::get(&mut i)?,
        turn: Code::get(&mut i)?,
        board: get_board(&mut i, rank)?,
        players: crate::convert::players_of(table),
        used: Code::get(&mut i)?,
        move_squares: Code::get(&mut i)?,
        pass_block: Code::get(&mut i)?,
    };
    let cell = i.take::<2>()?;
    let rslot = i.take::<2>()?;
    let mut form = [0u32; SLOTS];
    for f in form.iter_mut() {
        *f = get_desc(&mut i)?;
    }
    let zq = i.take::<{ ffb_fast::players::ZAP_HELD }>()?;
    let mut zf = [0u32; ffb_fast::players::ZAP_HELD];
    for f in zf.iter_mut() {
        *f = get_desc(&mut i)?;
    }
    let grant = grant_of_bytes(i.take::<2>()?)?;
    let wisdom = grant_of_bytes(i.take::<2>()?)?;
    let mut temps = [0u16; SLOTS];
    for t in temps.iter_mut() {
        *t = u16::from_le_bytes(i.take::<2>()?);
    }
    i.end()?;
    if !p.players.set_state(cell, rslot, &form, &temps, &zq, &zf, grant, wisdom) {
        return Err("the players' forms, temporaries, zap entries or grants out of range".into());
    }
    Ok(p)
}

/// The bytes of a position's players: the table, then the raise candidates of the match (a
/// converted position's table holds no raised candidate: `Players::cell` is `[0, 0]`).
/// (m37 r18 step 3b) The table as it holds its players (a zapped player's original under his
/// frog form): the position's forms are the position's bytes ([`position_bytes`]).
pub(crate) fn table_bytes(p: &Players) -> Vec<u8> {
    let mut o = Vec::with_capacity(9216);
    o.extend_from_slice(&FORMAT);
    let t: Table = *p.base_table();
    t.put(&mut o);
    p.raise().put(&mut o);
    // (m37 r18 step 4) A table holds no grant: the grant list is the position's
    // ([`position_bytes`]).
    o
}

/// A players' table and its raise candidates from [`table_bytes`] ([`CodecError::Version`] for
/// another format version).
pub(crate) fn table_of_bytes(b: &[u8]) -> Result<(Table, Raise), CodecError> {
    let mut i = In::new(after_header(b)?);
    let t = Table::get(&mut i)?;
    let r = Raise::get(&mut i)?;
    i.end()?;
    if !r.valid() {
        return Err(CodecError::Bad("raise candidates out of range".into()));
    }
    Ok((t, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{diff, position_of, SlotMap};
    use crate::harness::{new_oracle_game, AgentKind, Player};
    use ffb_engine::game_engine::GameEngine;
    use std::mem::size_of;

    /// A small generator for the randomized values.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0 >> 11
        }
        fn byte(&mut self) -> u8 {
            self.next() as u8
        }
        fn bit(&mut self) -> bool {
            self.next() & 1 == 1
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        fn skills(&mut self) -> SkillSet {
            SkillSet([self.next(), self.next(), self.next(), self.next() & 0xfff])
        }
    }

    fn random_player(r: &mut Lcg) -> PlayerData {
        let stats = [r.byte() as i8, r.byte() as i8, r.byte() as i8, r.byte() as i8, r.byte() as i8];
        let mut props = PropSet::EMPTY;
        for w in props.0.iter_mut() {
            *w = r.next();
        }
        let mut p = PlayerData::new(stats, r.skills(), props);
        p.base_agility = r.byte() as i8;
        p.base_strength = r.byte() as i8;
        p.wisdom_granted = r.bit();
        p.mighty_blow = r.byte() as i8;
        p.blood_lust = r.byte() as i8;
        p.lineman = r.bit();
        p.loner = r.byte() as i8;
        p.niggling = r.byte() as i8;
        p.get_even = r.next();
        p.hates = r.next() << 7;
        p.hatred = r.next() << 9;
        p.keywords = r.next() << 3;
        p.animosity = r.next() << 5;
        p.animosity_all = r.bit();
        p.can_pass = r.bit();
        p.thrall = r.bit();
        p.star = r.bit();
        p.weapon_penalty = r.byte() as i8;
        p.tandem = r.byte() & 3;
        p
    }

    /// Positions of real games (every decision of a few games, one slot map each).
    fn game_positions() -> Vec<(Position, SlotMap)> {
        let mut out = Vec::new();
        for (seed, home, away, agent) in [
            (3u64, "human", "orc", AgentKind::Random),
            (4, "skaven", "dwarf", AgentKind::Heuristic { temp_scale: 1.0 }),
            (5, "ogre", "wood_elf", AgentKind::Random),
        ] {
            let mut g = new_oracle_game(seed, home, away);
            let mut p = Player::new(agent, seed);
            let mut map: Option<SlotMap> = None;
            for _ in 0..3000 {
                if g.is_finished() || g.current_prompt().is_none() {
                    break;
                }
                if !map.as_ref().is_some_and(|m| m.covers(g.game())) {
                    map = SlotMap::of(g.game()).ok();
                }
                if let Some(m) = &map {
                    if let Ok(pos) = position_of(g.game(), m) {
                        out.push((pos, m.clone()));
                    }
                }
                let side = g.active_side();
                let a = p.act(&g);
                if g.apply(side, a).is_err() {
                    break;
                }
            }
        }
        out
    }

    /// (m37 r18 step 4) Both entries of the grant list (an Incorporeal grant and a Wisdom grant,
    /// on two players and on one) on the shared table: the position holds them, the table stays
    /// the one table of its content (no table per grant); the holders read the variants, each
    /// without his own entry reads as the conversion gives him (`without_grants`, `reads_as`);
    /// either entry goes alone; a zapped Wisdom holder keeps it on his frog and gets it back on
    /// the unzap; a Wisdom grant on the other team (no granter) and a second grant are refused.
    #[test]
    fn both_grants_are_the_positions_on_one_table() {
        use ffb_fast::enums::SkillId;
        use ffb_fast::players::{frog, tracked_enhancement, wisdom_enhancement, Grant};
        let player = |skills: &[SkillId]| {
            let mut p = PlayerData::EMPTY;
            p.stats = [6, 3, 3, 4, 8];
            let mut s = *p.skills();
            for k in skills {
                s.insert(*k);
            }
            p.set_skills(s);
            p
        };
        let mut props = PropSet::EMPTY;
        let q = ffb_fast::props::prop::CAN_GRANT_SKILLS_TO_TEAM_MATES;
        props.0[(q.0 >> 6) as usize] |= 1u64 << (q.0 & 63);
        for (gs, ws) in [(0u8, 1u8), (0, 0)] {
            let mut t0 = [PlayerData::EMPTY; SLOTS];
            t0[0] = player(&[SkillId::Incorporeal]);
            t0[1] = player(&[]);
            t0[2] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, props);
            t0[40] = player(&[]);
            let mut t = t0;
            let tracked = tracked_enhancement(&t[gs as usize], SkillId::Incorporeal).unwrap();
            t[gs as usize] = tracked;
            t[ws as usize] = wisdom_enhancement(&t[ws as usize], SkillId::Dauntless);
            // Each without its own entry.
            let dg = if gs == ws { wisdom_enhancement(&t0[gs as usize], SkillId::Dauntless) } else { t0[gs as usize] };
            let dw = if gs == ws { tracked } else { t0[ws as usize] };
            let g = Grant { slot: gs, skill: SkillId::Incorporeal };
            let w = Grant { slot: ws, skill: SkillId::Dauntless };
            assert_eq!(crate::convert::without_grants(&t, Some((g, dg)), Some((w, dw))), t0);
            let mut r = Raise::NONE;
            r.zap_plain = !0;
            let table = crate::convert::keep_table(&t0, &r).unwrap();
            assert!(table.var().is_some());
            let plain = crate::convert::players_of(table);
            let mut p = plain;
            assert!(p.set_grants(Some(g), Some(w)));
            assert!(crate::convert::reads_as(&p, &t, Some((g, dg)), Some((w, dw))));
            assert_eq!(p.identity(), plain.identity());
            assert_eq!(table_of_bytes(&table_bytes(&p)).unwrap(), (t0, r));
            // A second grant of either kind: refused.
            let mut x = p;
            assert!(!x.grant_tracked(gs) && !x.keep_wisdom(Grant { slot: 1, skill: SkillId::SureFeet }));
            // Either entry goes alone.
            let mut a = p;
            assert!(a.ungrant());
            assert_eq!((a.grant(), a.wisdom(), a[gs as usize]), (None, Some(w), dg));
            let mut b = p;
            assert!(b.unwisdom());
            assert_eq!((b.grant(), b.wisdom(), b[ws as usize]), (Some(g), None, dw));
            assert!(a.unwisdom() && b.ungrant());
            assert_eq!(a.to_table(), t0);
            assert_eq!(b.to_table(), t0);
            assert_eq!(a.canon(), plain.canon());
            // The granter grants his team only.
            let mut c = plain;
            assert!(!c.grant_wisdom(40, 0) && c.grant_wisdom(1, 0));
            assert!(c[1].has_skill(SkillId::BreakTackle) && c[1].wisdom_granted);
        }
        // A zapped Wisdom holder: the grant on his frog, back on him at the unzap.
        let mut t0 = [PlayerData::EMPTY; SLOTS];
        t0[1] = player(&[]);
        t0[2] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, props);
        let mut r = Raise::NONE;
        r.zap_plain = !0;
        let mut p = crate::convert::players_of(crate::convert::keep_table(&t0, &r).unwrap());
        assert!(p.grant_wisdom(1, 3));
        assert!(p.zap(1));
        assert_eq!(p[1], wisdom_enhancement(&frog(&t0[1]), SkillId::SureFeet));
        assert_eq!(p.wisdom_base_player().copied(), Some(frog(&t0[1])));
        let mut q = p;
        q.unzap_all();
        assert_eq!(q[1], wisdom_enhancement(&t0[1], SkillId::SureFeet));
        // The grant taken away from the frog: the unzap puts back the player without it.
        assert!(p.unwisdom());
        assert_eq!(p[1], frog(&t0[1]));
        p.unzap_all();
        assert_eq!(p[1], t0[1]);
    }

    fn leak(t: Table, r: Raise) -> &'static TableX {
        crate::convert::keep_table(&t, &r).unwrap()
    }

    /// The table players of a position: its players without its grants.
    fn root_of(p: &Players) -> Table {
        crate::convert::without_grants(&p.to_table(), p.grant().zip(p.base_player().copied()), p.wisdom().zip(p.wisdom_base_player().copied()))
    }

    /// Everything of two positions, part by part (a position has no `==`): `==` where the part
    /// has it, the board through its reads.
    fn assert_same(a: &Position, b: &Position, map: &SlotMap) {
        assert_eq!(a.target, b.target);
        assert_eq!(a.folded_blitz_target, b.folded_blitz_target);
        assert_eq!(a.g, b.g);
        assert_eq!(a.acting, b.acting);
        assert_eq!(a.turn, b.turn);
        assert_eq!(a.used, b.used);
        assert_eq!(a.pass_block, b.pass_block);
        // In coordinate order (`Code for MoveSquares`).
        assert_eq!(a.move_squares.as_slice().len(), b.move_squares.as_slice().len());
        assert_eq!(a.move_squares.sorted(), b.move_squares.sorted());
        let mut sorted = *a;
        sorted.move_squares.replace(&a.move_squares.sorted()[..a.move_squares.as_slice().len()]);
        assert!(ffb_fast::fastpath::same_position(&sorted, b));
        assert_eq!(a.players.to_table(), b.players.to_table());
        for s in 0..SLOTS as Slot {
            assert_eq!(a.board.coord(s), b.board.coord(s));
            assert_eq!(a.board.state(s), b.board.state(s));
            assert_eq!(a.board.arrival(s), b.board.arrival(s));
        }
        assert_eq!(a.board.arrival_counter(), b.board.arrival_counter());
        assert_eq!(a.board.chomps(), b.board.chomps());
        assert_eq!(a.board.blocked_or_moving(), b.board.blocked_or_moving());
        assert_eq!(a.board.occupied_squares(), b.board.occupied_squares());
        assert_eq!(a.board.tacklezone_squares(true), b.board.tacklezone_squares(true));
        assert_eq!(a.board.tacklezone_squares(false), b.board.tacklezone_squares(false));
        for x in -1..31 {
            for y in -1..16 {
                let c = Coord::new(x, y);
                assert_eq!(a.board.player_at(c), b.board.player_at(c), "{c:?}");
                assert_eq!(a.board.count_at(c), b.board.count_at(c), "{c:?}");
            }
        }
        assert_eq!(b.board.check(), Ok(()));
        assert_eq!(diff(a, b, map), diff(a, a, map));
    }

    /// Positions of real games, and the same positions with every part set to random values,
    /// come back from their bytes as they were; every position has the same length.
    #[test]
    fn positions_round_trip_through_their_bytes() {
        let positions = game_positions();
        assert!(positions.len() > 1000, "{}", positions.len());
        let len = position_bytes(&positions[0].0).len();
        let mut r = Lcg(42);
        let (mut granted, mut zapped, mut tempered) = (0usize, 0usize, 0usize);
        for (k, (p, map)) in positions.iter().enumerate() {
            let rank = map.id_rank();
            let table = leak(*p.players.base_table(), *p.players.raise());
            assert_eq!(*p.players.base_table(), root_of(&p.players));
            let b = position_bytes(p);
            assert_eq!(b.len(), len);
            let back = position_of_bytes(&b, &rank, table).unwrap();
            assert_same(p, &back, map);
            assert_eq!(position_bytes(&back), b);
            // The table and its raise candidates (step 4: no grant).
            let tb = table_bytes(&p.players);
            assert_eq!(table_of_bytes(&tb).unwrap(), (*p.players.base_table(), *p.players.raise()));
            if k % 7 != 0 {
                continue;
            }
            // Random values in every part the game leaves at its defaults.
            let mut q = *p;
            q.target = r.bit().then(|| TargetSel {
                status: r.byte(),
                selected: r.byte(),
                committed: r.bit(),
                old_state: r.bit().then(|| PState(r.next() as u32)),
                used_skills: r.skills(),
            });
            q.folded_blitz_target = r.byte();
            q.acting.slot = r.byte();
            q.acting.action = r.bit().then(|| PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize]);
            q.acting.old_state = r.bit().then(|| PState(r.next() as u32));
            q.acting.flags = r.next() as u32;
            q.acting.used_skills = r.skills();
            q.acting.current_move = r.next() as i16;
            q.acting.strength = r.next() as i16;
            q.acting.wisdom_target = r.byte();
            for t in q.turn.iter_mut() {
                t.turn_nr = r.next() as i16;
                t.leader_state = LeaderState::ALL[r.below(LeaderState::COUNT as u64) as usize];
                t.flags = r.next() as u16;
                t.acted = r.next() as u32;
                t.inducements = r.byte();
                t.blitzing = r.byte();
                t.ko_recovery_bonus = r.byte() as i8;
                t.bribes_used = r.byte() as i8;
                t.wizards = r.byte() as i8;
                t.rocks = r.byte() as i8;
                t.biased_refs = r.byte() as i8;
                t.mortuary_left = r.byte() as i8;
                t.plague_regen_left = r.byte() as i8;
                t.pastries_left = r.byte() as i8;
            }
            q.g.status = GameStatus::ALL[r.below(GameStatus::COUNT as u64) as usize];
            q.g.turn_mode = TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize];
            q.g.last_turn_mode = r.bit().then(|| TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize]);
            q.g.pass_old_turn_mode = r.bit().then(|| TurnMode::ALL[r.below(TurnMode::COUNT as u64) as usize]);
            q.g.original_bombardier = r.below(40) as u8;
            q.g.throw_two_bombs = r.bit().then(|| r.bit());
            q.g.allow_move_after_bomb = r.bit();
            q.g.bomb = if r.bit() { Coord { x: r.below(26) as i8, y: r.below(15) as i8 } } else { Coord::NONE };
            q.g.bomb_moving = r.bit();
            q.g.defender_action = r.bit().then(|| PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize]);
            q.g.thrower_action = r.bit().then(|| PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize]);
            q.g.weather = Weather::ALL[r.below(Weather::COUNT as u64) as usize];
            q.g.pass_coordinate = Coord::new(r.byte() as i8, r.byte() as i8);
            q.g.score = [r.next() as i16, r.next() as i16];
            q.g.penalty_score = [r.byte() as i8, r.byte() as i8];
            q.g.leaders = [r.next() as u32, r.next() as u32];
            q.g.zapped = [r.next() as u32, r.next() as u32];
            q.g.modified = [r.next() as i32, r.next() as i32];
            q.g.shadowers = [r.byte(), r.byte(), r.byte(), r.byte()];
            q.g.shadow_counts = [r.byte(), r.byte(), r.byte(), r.byte()];
            q.g.moles = [r.bit(), r.bit()];
            q.g.options = r.next() as u32;
            q.g.raised = [r.bit(), r.bit()];
            q.g.chainsaw_turnover = r.below(4) as u8;
            q.g.swoop_distance = r.byte() as i8;
            q.g.trap_doors = r.bit();
            q.g.fouling_frenzy = [r.bit(), r.bit()];
            q.g.under_scrutiny = [r.bit(), r.bit()];
            q.g.pregame.team_value = [r.next() as i32, r.next() as i32];
            q.g.pregame.free_cash = r.next() as i32;
            q.g.pregame.flags = r.next() as u16;
            for t in q.g.pregame.costs.iter_mut() {
                for c in t.iter_mut() {
                    *c = r.next() as u16;
                }
            }
            q.g.overlay = Overlay::EMPTY;
            for _ in 0..r.below(Overlay::CAP as u64 + 1) {
                // The kinds HATRED, SNACK and HEX.
                q.g.overlay.add(r.below(64) as u8, 1 + r.below(3) as u8, r.byte());
            }
            for u in q.used.iter_mut() {
                *u = UsedSet([r.next(), r.next()]);
            }
            let mut squares = Vec::new();
            for _ in 0..r.below(MoveSquares::CAP as u64 + 1) {
                let c = Coord::new(r.below(26) as i8, r.below(15) as i8);
                if !squares.iter().any(|m: &MoveSq| m.c == c) {
                    // (No Furious Outburst marker: next to entries on its derived squares, which
                    // a real position never holds, its expansion depends on the entries' order.)
                    squares.push(MoveSq { c, dodge: r.byte().min(ffb_fast::fo_squares::FO_MARK - 1), gfi: r.byte() });
                }
            }
            q.move_squares.replace(&squares);
            // Random chomps (the board's set, loaded as the bridge loads them).
            for _ in 0..r.below(ffb_fast::board::CHOMPS as u64 + 1) {
                q.board.load_chomp(r.below(SLOTS as u64) as Slot, r.below(SLOTS as u64) as Slot);
            }
            for w in q.pass_block.states.iter_mut() {
                *w = r.next() as i16;
            }
            q.pass_block.home = r.bit();
            q.pass_block.old_acting_state = r.bit().then(|| PState(r.next() as u32));
            q.pass_block.old_acting = r.bit().then(|| Acting {
                slot: r.byte(),
                action: r.bit().then(|| PlayerAction::ALL[r.below(PlayerAction::COUNT as u64) as usize]),
                current_move: r.next() as i16,
                strength: r.next() as i16,
                old_state: r.bit().then(|| PState(r.next() as u32)),
                flags: r.next() as u32,
                used_skills: r.skills(),
                wisdom_target: r.byte(),
            });
            q.pass_block.old_defender = r.byte();
            q.pass_block.old_target = r.bit().then(|| TargetSel {
                status: r.byte(),
                selected: r.byte(),
                committed: r.bit(),
                old_state: r.bit().then(|| PState(r.next() as u32)),
                used_skills: r.skills(),
            });
            let mut t = p.players.to_table();
            for pl in t.iter_mut() {
                *pl = random_player(&mut r);
            }
            // Random raise candidates: per team held or not, 0 to RAISE_CANDIDATES random players, a slot of
            // the team.
            let mut raise = Raise::NONE;
            for k in 0..2 {
                raise.held[k] = r.bit();
                raise.n[k] = r.below(ffb_fast::players::RAISE_CANDIDATES as u64 + 1) as u8;
                raise.missing[k] = r.bit();
                let team = ffb_fast::board::TEAM_SLOTS;
                raise.slot[k] = (k * team) as Slot + r.below(team as u64) as Slot;
                for c in raise.cands[k].iter_mut() {
                    *c = random_player(&mut r);
                }
                // Random hire candidates.
                let h = &mut raise.hires;
                h.held[k] = r.bit();
                h.n[k] = r.below(ffb_fast::players::HIRE_CANDIDATES as u64 + 1) as u8;
                for c in 0..ffb_fast::players::HIRE_CANDIDATES {
                    h.kind[k][c] = r.byte();
                    h.key[k][c] = r.next() as u16;
                    h.name[k][c] = r.next() as u32;
                    h.cost[k][c] = r.next() as u16;
                    h.trainable[k][c] = r.byte();
                    h.data[k][c] = random_player(&mut r);
                    h.hireable[k][c] = r.bit();
                    h.merc_drop[k][c] = r.skills();
                    h.merc_keep[k][c] = r.skills();
                    h.categories[k][c] = r.next() as u16;
                }
                h.both[k] = r.bit();
                h.rookies_held[k] = r.bit();
                h.rookie_n[k] = r.below(ffb_fast::players::ROOKIE_CANDIDATES as u64 + 1) as u8;
                for c in 0..ffb_fast::players::ROOKIE_CANDIDATES {
                    h.rookie[k][c] = random_player(&mut r);
                    h.rookie_trainable[k][c] = r.byte();
                    h.rookie_categories[k][c] = r.next() as u16;
                }
            }
            raise.hires.merc_skill_cost = r.next() as u16;
            raise.zap_plain = r.next();
            for s in 0..SLOTS {
                raise.hires.trainable_slots[s] = r.byte();
                raise.hires.categories_slots[s] = r.next() as u16;
                raise.hires.kind_slots[s] = r.byte();
                raise.hires.name_slots[s] = r.next() as u32;
                // (step 5) Half the slots without: the position's temporaries go there.
                raise.temps[s] = if s % 2 == 0 { 0 } else { r.next() as u16 };
                raise.jump[s] = r.byte() & 0x3f;
            }
            let table = leak(t, raise);
            q.players = Players::shared(table);
            // (m37 r18 step 4) Random grants (each made where the table holds its variant) and
            // (step 3b) random zaps: the forms, entries and grants are the position's bytes.
            let mut moves = 0;
            ffb_fast::players::set_append(ffb_fast_start::game_start::append_forms);
            for _ in 0..r.below(ffb_fast::players::ZAP_HELD as u64 + 4) {
                let s = r.below(SLOTS as u64) as Slot;
                moves += match r.below(5) {
                    0 => q.players.grant_tracked(s) as usize,
                    1 => q.players.grant_wisdom(s, r.below(4) as usize) as usize,
                    // (step 5) A prayer's temporaries on him (his forms appended).
                    2 => {
                        let ok = q.players.add_temp(s, 1 << r.below(6));
                        tempered += ok as usize;
                        ok as usize
                    }
                    _ => q.players.zap(s) as usize,
                };
            }
            granted += (q.players.grant().is_some() || q.players.wisdom().is_some()) as usize;
            zapped += (moves > 0) as usize;
            let b = position_bytes(&q);
            assert_eq!(b.len(), len);
            let back = position_of_bytes(&b, &rank, table).unwrap();
            assert_same(&q, &back, map);
            assert_eq!((back.players.grant(), back.players.wisdom()), (q.players.grant(), q.players.wisdom()));
            // (step 5) The keys, not the forms' places: the store may hand the forms out in
            // another order when other positions appended first.
            assert!((0..SLOTS).all(|s| back.players.key(s) == q.players.key(s)));
            assert_eq!(back.players.temps_all(), q.players.temps_all());
            assert_eq!(position_bytes(&back), b);
            let tb = table_bytes(&q.players);
            assert_eq!(table_of_bytes(&tb).unwrap(), (t, table.raise));
        }
        println!("CODEC random positions with a grant {granted}, with a move {zapped}, temporaries added {tempered}");
        assert!(granted > 0);
        assert!(tempered > 0);
        println!("CODEC positions={} bytes per position={len}", positions.len());
    }

    /// Every enum value comes back from its byte; a byte past the last one, a bool other than
    /// 0 / 1, and cut bytes are errors.
    #[test]
    fn bad_bytes_are_errors() {
        fn all<T: Code + PartialEq + std::fmt::Debug + Copy>(v: &[T]) {
            for x in v {
                let mut o = Vec::new();
                x.put(&mut o);
                assert_eq!(T::get(&mut In::new(&o)).unwrap(), *x);
            }
        }
        all(&GameStatus::ALL);
        all(&LeaderState::ALL);
        all(&PlayerAction::ALL);
        all(&TurnMode::ALL);
        all(&Weather::ALL);
        assert!(Weather::get(&mut In::new(&[Weather::COUNT as u8])).is_err());
        assert!(bool::get(&mut In::new(&[2])).is_err());
        assert!(u32::get(&mut In::new(&[1, 2, 3])).is_err());
        let p = Position::blank();
        let b = position_bytes(&p);
        let rank: [u8; SLOTS] = std::array::from_fn(|i| i as u8);
        assert!(position_of_bytes(&b, &rank, &ffb_fast::players::BLANK).is_ok());
        assert!(position_of_bytes(&b[..b.len() - 1], &rank, &ffb_fast::players::BLANK).is_err());
        let mut longer = b.clone();
        longer.push(0);
        assert!(position_of_bytes(&longer, &rank, &ffb_fast::players::BLANK).is_err());
        // (m37 r18 step 3b) The players' part (raise cells, a form per slot, the zap entries'
        // slots and forms) is checked: a form out of range, a form the table does not hold, an
        // entry's slot or form out of range and a raise cell past the candidates are errors,
        // never a wild read.
        let zh = ffb_fast::players::ZAP_HELD;
        let tl = 2 * SLOTS;
        // (Step 7) The raise slots after the cells; a table form is one byte (`put_desc`).
        let at = b.len() - (2 + 2 + SLOTS + 2 * zh + 4 + tl);
        let bad = |i: usize, v: u8| {
            let mut x = b.clone();
            x[i] = v;
            position_of_bytes(&x, &rank, &ffb_fast::players::BLANK).is_err()
        };
        // (step 5) Temporaries on an empty slot, a code `temp::apply` refuses.
        let tp = b.len() - tl;
        assert!(bad(tp + 2 * 3, 1));
        assert!(bad(tp + 2 * 3 + 1, 0xFF));
        // (step 4) The grant list: a slot out of range, a free entry with a skill, a grant the
        // table holds no variant for.
        let g = b.len() - 4 - tl;
        assert!(bad(g, SLOTS as u8));
        assert!(bad(g + 1, 1));
        assert!(bad(g + 2, 3));
        let mut x = b.clone();
        x[g] = 3;
        x[g + 1] = ffb_fast::enums::SkillId::Incorporeal as u8;
        assert!(position_of_bytes(&x, &rank, &ffb_fast::players::BLANK).is_err());
        assert!(bad(at, 1));
        assert!(bad(at + 2, 40));
        assert!(bad(at + 4 + 5, ffb_fast::players::FORMS as u8));
        assert!(bad(at + 4 + 5, 255));
        assert!(bad(at + 4 + 5, ffb_fast::players::FROG_FORM as u8 + 5));
        // A virtual base's escape without its origin bytes is cut short.
        assert!(bad(at + 4 + 5, 0xF0));
        assert!(bad(at + 4 + SLOTS, SLOTS as u8));
        assert!(bad(at + 4 + SLOTS + zh, ffb_fast::players::FORMS as u8));
        // A frog form the table holds, and an entry in range, come back.
        let mut x = ffb_fast::players::TableX::plain(std::array::from_fn(|_| {
            PlayerData::new([6, 3, 3, 4, 8], ffb_fast::state::SkillSet::EMPTY, ffb_fast::props::PropSet::EMPTY)
        }));
        // Every player's temporaries known (nothing temporary), as the start has them.
        x.raise.zap_plain = !0;
        let home = ffb_fast_start::game_start::keep_table(x);
        let mut q = Position::blank();
        q.players = Players::shared(home);
        assert!(q.players.zap(5));
        let qb = position_bytes(&q);
        let back = position_of_bytes(&qb, &rank, home).unwrap();
        assert_eq!(back.players.canon(), q.players.canon());
        assert_eq!(back.players[5], q.players[5]);
    }

    /// (m38) A buffer of another format is the version error, never a read: an m37-shaped
    /// position (the same fields, no header: what an m37 recording held), a position and a
    /// table of another version byte, and a buffer cut inside the header. A buffer cut after
    /// the header is a field error.
    #[test]
    fn another_format_version_is_the_version_error() {
        let rank: [u8; SLOTS] = std::array::from_fn(|i| i as u8);
        let err = |x: &[u8]| position_of_bytes(x, &rank, &ffb_fast::players::BLANK).err();
        let b = position_bytes(&Position::blank());
        assert_eq!(b[..4], FORMAT);
        assert_eq!(err(&b), None);
        // m37 shape: the fields alone. Its first byte is the target's tag, never the magic.
        let m37 = &b[FORMAT.len()..];
        assert_eq!(err(m37), Some(CodecError::Version { found: None }));
        // Another version byte, same fields.
        for v in [0, FORMAT_VERSION + 1, 0xFF] {
            let mut x = b.clone();
            x[3] = v;
            assert_eq!(err(&x), Some(CodecError::Version { found: Some(v) }));
        }
        // Truncated: inside the header, then after it.
        for n in 0..FORMAT.len() {
            assert_eq!(err(&b[..n]), Some(CodecError::Version { found: None }));
        }
        assert!(matches!(err(&b[..FORMAT.len()]), Some(CodecError::Bad(_))));
        assert!(matches!(err(&b[..b.len() / 2]), Some(CodecError::Bad(_))));
        // The table, the same way.
        let tb = table_bytes(&Position::blank().players);
        assert_eq!(tb[..4], FORMAT);
        assert!(table_of_bytes(&tb).is_ok());
        assert_eq!(table_of_bytes(&tb[FORMAT.len()..]).unwrap_err(), CodecError::Version { found: None });
        let mut x = tb.clone();
        x[3] = FORMAT_VERSION + 1;
        assert_eq!(table_of_bytes(&x).unwrap_err(), CodecError::Version { found: Some(FORMAT_VERSION + 1) });
        assert!(matches!(table_of_bytes(&tb[..tb.len() - 1]), Err(CodecError::Bad(_))));
        // The message names the versions.
        assert!(String::from(CodecError::Version { found: Some(0) }).contains(&format!("reads {FORMAT_VERSION}")));
    }

    /// (m37 r18) The sizes of the release layout (ffb_fast built without its test cfg): the
    /// position a search copies, its players, and a kept player table.
    #[test]
    fn the_release_sizes() {
        let sizes = (size_of::<Position>(), size_of::<Players>(), size_of::<ffb_fast::players::TableX>(), size_of::<ffb_fast::game::Game>());
        println!("SIZES Position Players TableX Game: {sizes:?}");
    }

    /// A reminder for the types written through their public reads (their private fields
    /// cannot be named here): a change of their size is likely a field added, which this file
    /// must write. Check `put` / `get` of the type, then the size here.
    #[test]
    fn the_types_with_private_fields_have_the_fields_this_file_writes() {
        let sizes = [size_of::<PlayerData>(), size_of::<Board>(), size_of::<MoveSquares>(), size_of::<Overlay>()];
        println!("CODEC sizes PlayerData Board MoveSquares Overlay: {sizes:?}");
        assert_eq!(size_of::<PlayerData>(), 160, "PlayerData changed: see Code for PlayerData");
        assert_eq!(size_of::<Board>(), 1680, "Board changed: see put_board / get_board");
        assert_eq!(size_of::<MoveSquares>(), 97, "MoveSquares changed: see Code for MoveSquares");
        assert_eq!(size_of::<Overlay>(), 25, "Overlay changed: see Code for Overlay");
    }
}
