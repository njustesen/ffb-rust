//! The differential cache: what the existing engine contributes to a differential game
//! (`runner::diff_game_on`), recorded once, so that later runs play only the fast core.
//!
//! A live diff decision costs roughly 35 µs of agent, 30 µs of engine, 65 µs of step JSON
//! (`oracle_stack`), 75 µs of `position_of` and 15 µs of loading and comparing; the fast core
//! takes under 1 µs (`profile_live_diff_decisions` below). The conversion of the engine's game
//! is most of it, so a recording keeps the converted position as well as the engine's own
//! answers. Positions and players' tables are written field by field (`codec.rs`): the same
//! bytes in every run, no padding read, no `unsafe`.
//!
//! What a recording keeps, per engine state (the state advances with every applied action),
//! is exactly what the runner asked the engine there ([`EngineSide`]): whether the game is over,
//! the dice count, the `Still` key, the prompt's name, the slot map and whether it still covers
//! the game, the view (position as converted by `position_of`, dice count, collections stream,
//! kick-off check, locked pushback square, the coaches' dodge-block setting, the step stack as
//! the engine's JSON), the agent's action (the engine's `Action` as JSON), the result of
//! applying it. The step JSON is turned into fast-core entries (`load_payload`, the masks of
//! `compare`, `rules::ported`) when a view is made, by the build that replays, so a porting
//! round or a tuning round keeps the recordings valid; a change of what the recording itself
//! holds changes the key (`build.rs`).
//!
//! A question the recording cannot answer (a build that asks the engine at another state, or
//! for another fact, or with another slot map) is a [`Miss`]: the game is played live and
//! recorded again. A replay that ends with a difference is played live once more (unless
//! `only`) and the live verdict is kept; a disagreement is counted (`mismatches`).

use crate::codec::{position_bytes, position_of_bytes, table_bytes};
use crate::convert::{diff, SlotMap};
use crate::runner::stack_view;
use crate::stack_convert::oracle_stack_of;
use crate::view::{facts, EngineSide, Live, Miss, StackView, View};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::step::GameState;
use ffb_fast::board::SLOTS;
use ffb_fast::players::{Players, TableX};
use ffb_fast::state::Position;
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Mutex;

/// How a run uses the recordings (`cache_run.rs`, not in the key).
pub use crate::cache_run::{Cache, CacheStats};

/// The key of every recording this build makes and reads: the sources (`build.rs`), the
/// engine's environment variables, and the constants the conversion takes from the fast core.
/// (The layout of a position is not in it: `codec.rs` writes the fields, not the memory.)
pub fn cache_key() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(env!("FFB_CACHE_BUILD_KEY").as_bytes());
    // The engine and the harness read these (`FFB_TEAMS_DIR`, `FFB_GAME_OPTIONS`, ...); the
    // fast core's own (`FFB_FAST_*`) do not change what the engine does.
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| (k.starts_with("FFB_") || k.starts_with("PARITY_")) && !k.starts_with("FFB_FAST_"))
        .collect();
    vars.sort();
    for (k, v) in vars {
        h.update(format!("\nenv {k}={v}").as_bytes());
    }
    {
        use ffb_fast::reroll::named;
        h.update(format!("\ntrap doors {:?}", ffb_fast::steps::trap_door::TRAP_DOOR_SQUARES).as_bytes());
        h.update(format!("\nnamed {} {}", named::NONE, named::NO_SOURCE).as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------------------------
// The recording.

/// The view of one state.
#[derive(Clone, PartialEq, Debug)]
struct ViewRec {
    /// The slot map the view was made with (index into `GameRec::maps`).
    map: u32,
    calls: u64,
    collections: Result<u64, u32>,
    /// The table (index into `GameRec::tables`) and the bytes of the position
    /// (`codec::position_bytes`), or the error.
    pos: Result<(u32, Vec<u8>), u32>,
    /// Index into `GameRec::stacks`.
    stack: u32,
    kickoff: Result<(), u32>,
    locked: bool,
    dodge: bool,
    /// A team's inducement set is not empty (`View::inducements`).
    inducements: bool,
}

/// What the runner asked the engine at one state (strings are indices into `GameRec::strings`).
#[derive(Clone, PartialEq, Debug, Default)]
struct StateRec {
    over: Option<(bool, bool)>,
    calls: Option<u64>,
    still: Option<[u32; 3]>,
    prompt: Option<u32>,
    covers: Option<(u32, bool)>,
    slot_map: Option<Option<u32>>,
    view: Option<ViewRec>,
    /// The side (home) and the action's JSON.
    act: Option<(bool, u32)>,
    /// `Err`: the engine's message, the prompt's name after it.
    apply: Option<Result<(), (u32, u32)>>,
}

/// The engine's step JSON at a state: each step's JSON text (index into `GameRec::strings`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct StackRec {
    current: Option<u32>,
    steps: Vec<u32>,
    self_on_stack: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct GameRec {
    /// The key and the game (`Cache::identity`).
    pub(crate) identity: String,
    strings: Vec<String>,
    /// The players' tables of the positions, as bytes (`codec::table_bytes`).
    tables: Vec<Vec<u8>>,
    maps: Vec<SlotMap>,
    stacks: Vec<StackRec>,
    states: Vec<StateRec>,
}

const MAGIC: &[u8; 8] = b"FFBDIFFR";

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn var(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.0.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.var(b.len() as u64);
        self.0.extend_from_slice(b);
    }
    fn res<T>(&mut self, r: &Result<T, u32>, ok: impl FnOnce(&mut W, &T)) {
        match r {
            Ok(v) => {
                self.u8(1);
                ok(self, v);
            }
            Err(e) => {
                self.u8(0);
                self.var(*e as u64);
            }
        }
    }
}

struct R<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> R<'a> {
    fn u8(&mut self) -> Result<u8, String> {
        let v = *self.b.get(self.at).ok_or("recording ends early")?;
        self.at += 1;
        Ok(v)
    }
    fn var(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("bad number".into())
    }
    fn ix(&mut self) -> Result<u32, String> {
        u32::try_from(self.var()?).map_err(|_| "bad index".to_string())
    }
    fn bytes(&mut self) -> Result<&'a [u8], String> {
        let n = self.var()? as usize;
        let end = self.at.checked_add(n).filter(|e| *e <= self.b.len()).ok_or("recording ends early")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn str(&mut self) -> Result<String, String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| "bad text".to_string())
    }
    fn res<T>(&mut self, ok: impl FnOnce(&mut R<'a>) -> Result<T, String>) -> Result<Result<T, u32>, String> {
        Ok(match self.u8()? {
            1 => Ok(ok(self)?),
            0 => Err(self.ix()?),
            _ => return Err("bad tag".into()),
        })
    }
}

/// The recording as bytes (before compression). Positions are written as the difference
/// (xor) from the position before them, which is mostly zeros.
pub(crate) fn encode(g: &GameRec) -> Vec<u8> {
    let mut w = W::default();
    w.0.extend_from_slice(MAGIC);
    w.bytes(g.identity.as_bytes());
    w.var(g.strings.len() as u64);
    for s in &g.strings {
        w.bytes(s.as_bytes());
    }
    w.var(g.tables.len() as u64);
    for t in &g.tables {
        w.bytes(t);
    }
    w.var(g.maps.len() as u64);
    for m in &g.maps {
        w.var(m.ids.len() as u64);
        for id in &m.ids {
            w.bytes(id.as_bytes());
        }
        w.bytes(m.teams[0].as_bytes());
        w.bytes(m.teams[1].as_bytes());
        w.var(m.customs.len() as u64);
        for c in &m.customs {
            w.bytes(c.as_bytes());
        }
        for ids in &m.raise {
            w.var(ids.len() as u64);
            for id in ids {
                w.bytes(id.as_bytes());
            }
        }
    }
    w.var(g.stacks.len() as u64);
    for s in &g.stacks {
        match s.current {
            Some(c) => {
                w.u8(1);
                w.var(c as u64);
            }
            None => w.u8(0),
        }
        w.var(s.steps.len() as u64);
        for i in &s.steps {
            w.var(*i as u64);
        }
        w.u8(s.self_on_stack as u8);
    }
    w.var(g.states.len() as u64);
    let mut prev: Vec<u8> = Vec::new();
    for s in &g.states {
        let flags = [
            s.over.is_some(),
            s.calls.is_some(),
            s.still.is_some(),
            s.prompt.is_some(),
            s.covers.is_some(),
            s.slot_map.is_some(),
            s.view.is_some(),
            s.act.is_some(),
            s.apply.is_some(),
        ]
        .iter()
        .enumerate()
        .fold(0u64, |f, (i, b)| f | (*b as u64) << i);
        w.var(flags);
        if let Some((a, b)) = s.over {
            w.u8(a as u8 | (b as u8) << 1);
        }
        if let Some(c) = s.calls {
            w.var(c);
        }
        if let Some(k) = s.still {
            k.iter().for_each(|i| w.var(*i as u64));
        }
        if let Some(p) = s.prompt {
            w.var(p as u64);
        }
        if let Some((m, c)) = s.covers {
            w.var(m as u64);
            w.u8(c as u8);
        }
        if let Some(m) = s.slot_map {
            match m {
                Some(m) => {
                    w.u8(1);
                    w.var(m as u64);
                }
                None => w.u8(0),
            }
        }
        if let Some(v) = &s.view {
            w.var(v.map as u64);
            w.var(v.calls);
            w.res(&v.collections, |w, c| w.var(*c));
            w.res(&v.pos, |w, (t, bytes)| {
                w.var(*t as u64);
                let delta: Vec<u8> = if prev.len() == bytes.len() {
                    bytes.iter().zip(&prev).map(|(a, b)| a ^ b).collect()
                } else {
                    bytes.clone()
                };
                w.bytes(&delta);
                prev = bytes.clone();
            });
            w.var(v.stack as u64);
            w.res(&v.kickoff, |_, _| {});
            w.u8(v.locked as u8 | (v.dodge as u8) << 1 | (v.inducements as u8) << 2);
        }
        if let Some((home, a)) = s.act {
            w.u8(home as u8);
            w.var(a as u64);
        }
        if let Some(r) = &s.apply {
            match r {
                Ok(()) => w.u8(1),
                Err((e, p)) => {
                    w.u8(0);
                    w.var(*e as u64);
                    w.var(*p as u64);
                }
            }
        }
    }
    w.0
}

pub(crate) fn decode(b: &[u8]) -> Result<GameRec, String> {
    if b.len() < MAGIC.len() || &b[..MAGIC.len()] != MAGIC {
        return Err("not a recording".into());
    }
    let mut r = R { b, at: MAGIC.len() };
    let mut g = GameRec { identity: r.str()?, ..GameRec::default() };
    for _ in 0..r.var()? {
        g.strings.push(r.str()?);
    }
    for _ in 0..r.var()? {
        g.tables.push(r.bytes()?.to_vec());
    }
    for _ in 0..r.var()? {
        let mut ids = Vec::new();
        for _ in 0..r.var()? {
            ids.push(r.str()?);
        }
        let teams = [r.str()?, r.str()?];
        let mut customs = Vec::new();
        for _ in 0..r.var()? {
            customs.push(r.str()?);
        }
        let mut raise: [Vec<String>; 2] = Default::default();
        for ids in raise.iter_mut() {
            for _ in 0..r.var()? {
                ids.push(r.str()?);
            }
        }
        g.maps.push(SlotMap { ids, teams, customs, raise });
    }
    for _ in 0..r.var()? {
        let current = match r.u8()? {
            1 => Some(r.ix()?),
            _ => None,
        };
        let mut steps = Vec::new();
        for _ in 0..r.var()? {
            steps.push(r.ix()?);
        }
        g.stacks.push(StackRec { current, steps, self_on_stack: r.u8()? != 0 });
    }
    let mut prev: Vec<u8> = Vec::new();
    for _ in 0..r.var()? {
        let flags = r.var()?;
        let has = |i: u32| flags & 1 << i != 0;
        let mut s = StateRec::default();
        if has(0) {
            let v = r.u8()?;
            s.over = Some((v & 1 != 0, v & 2 != 0));
        }
        if has(1) {
            s.calls = Some(r.var()?);
        }
        if has(2) {
            s.still = Some([r.ix()?, r.ix()?, r.ix()?]);
        }
        if has(3) {
            s.prompt = Some(r.ix()?);
        }
        if has(4) {
            s.covers = Some((r.ix()?, r.u8()? != 0));
        }
        if has(5) {
            s.slot_map = Some(match r.u8()? {
                1 => Some(r.ix()?),
                _ => None,
            });
        }
        if has(6) {
            let map = r.ix()?;
            let calls = r.var()?;
            let collections = r.res(|r| r.var())?;
            let pos = r.res(|r| {
                let t = r.ix()?;
                let delta = r.bytes()?;
                let bytes: Vec<u8> = if prev.len() == delta.len() {
                    delta.iter().zip(&prev).map(|(a, b)| a ^ b).collect()
                } else {
                    delta.to_vec()
                };
                prev = bytes.clone();
                Ok((t, bytes))
            })?;
            let stack = r.ix()?;
            let kickoff = r.res(|_| Ok(()))?;
            let f = r.u8()?;
            s.view = Some(ViewRec { map, calls, collections, pos, stack, kickoff, locked: f & 1 != 0, dodge: f & 2 != 0, inducements: f & 4 != 0 });
        }
        if has(7) {
            s.act = Some((r.u8()? != 0, r.ix()?));
        }
        if has(8) {
            s.apply = Some(match r.u8()? {
                1 => Ok(()),
                _ => Err((r.ix()?, r.ix()?)),
            });
        }
        g.states.push(s);
    }
    if r.at != b.len() {
        return Err("bytes after the recording".into());
    }
    Ok(g)
}

// ---------------------------------------------------------------------------------------------
// Positions as bytes (`codec.rs`).

/// The tables of the replayed positions with their raise candidates, one per content for the
/// life of the process, each with the tables a raise leads to, made as `convert::position_of`
/// makes its own (`convert::keep_table`, `TableX::build`).
fn shared_table_of_bytes(b: &[u8]) -> Result<&'static TableX, String> {
    static TABLES: Mutex<Option<HashMap<Vec<u8>, &'static TableX>>> = Mutex::new(None);
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    let tables = tables.get_or_insert_with(HashMap::new);
    if let Some(t) = tables.get(b) {
        return Ok(t);
    }
    let (t, r, g, w) = crate::codec::table_of_bytes(b)?;
    let t = match w {
        Some(w) => crate::convert::keep_wisdom_table(&t, &r, w)?,
        None => crate::convert::keep_table(&t, &r, g)?,
    };
    tables.insert(b.to_vec(), t);
    Ok(t)
}

/// Whether a position decoded from its bytes is the position, with its move squares in
/// coordinate order (as `codec.rs` writes them): every field (`fastpath::same_position`), the
/// board's own check, the comparison, and the decoded position's bytes.
fn comes_back(p: &Position, back: &Position, bytes: &[u8], map: &SlotMap) -> bool {
    let mut want = *p;
    let n = p.move_squares.as_slice().len();
    want.move_squares.replace(&p.move_squares.sorted()[..n]);
    ffb_fast::fastpath::same_position(&want, back)
        && back.players.raise() == p.players.raise()
        && back.players.cell() == p.players.cell()
        && back.board.check().is_ok()
        && diff(p, back, map) == diff(p, p, map)
        && position_bytes(back) == bytes
}

// ---------------------------------------------------------------------------------------------
// Recording.

/// The live engine with everything the runner asks it written down.
pub(crate) struct Recorder<'t> {
    live: Live<'t>,
    pub(crate) rec: GameRec,
    strings: HashMap<String, u32>,
    tables: HashMap<Vec<u8>, u32>,
    stacks: HashMap<StackRec, u32>,
    state: usize,
    /// Why the recording cannot be kept (a value that does not come back from its bytes).
    pub(crate) broken: Option<String>,
}

impl<'t> Recorder<'t> {
    pub(crate) fn new(live: Live<'t>, identity: String) -> Recorder<'t> {
        Recorder {
            live,
            rec: GameRec { identity, ..GameRec::default() },
            strings: HashMap::new(),
            tables: HashMap::new(),
            stacks: HashMap::new(),
            state: 0,
            broken: None,
        }
    }

    fn st(&mut self) -> &mut StateRec {
        while self.rec.states.len() <= self.state {
            self.rec.states.push(StateRec::default());
        }
        &mut self.rec.states[self.state]
    }

    fn string(&mut self, s: &str) -> u32 {
        if let Some(i) = self.strings.get(s) {
            return *i;
        }
        let i = self.rec.strings.len() as u32;
        self.rec.strings.push(s.to_string());
        self.strings.insert(s.to_string(), i);
        i
    }

    /// A JSON value as text; the text must read back as the same value.
    fn json(&mut self, v: &Value) -> u32 {
        let text = v.to_string();
        if !self.strings.contains_key(&text) && serde_json::from_str::<Value>(&text).ok().as_ref() != Some(v) {
            self.broken.get_or_insert_with(|| format!("step JSON does not read back: {text}"));
        }
        self.string(&text)
    }

    fn map(&mut self, m: &SlotMap) -> u32 {
        match self.rec.maps.iter().position(|x| x == m) {
            Some(i) => i as u32,
            None => {
                self.rec.maps.push(m.clone());
                (self.rec.maps.len() - 1) as u32
            }
        }
    }

    fn table(&mut self, t: &Players) -> u32 {
        let b = table_bytes(t);
        if let Some(i) = self.tables.get(&b) {
            return *i;
        }
        let i = self.rec.tables.len() as u32;
        self.rec.tables.push(b.clone());
        self.tables.insert(b, i);
        i
    }
}

impl EngineSide for Recorder<'_> {
    fn game(&self) -> Option<&GameState> {
        Some(&self.live.g)
    }
    fn over(&mut self) -> Result<(bool, bool), Miss> {
        let v = self.live.over()?;
        self.st().over = Some(v);
        Ok(v)
    }
    fn calls(&mut self) -> Result<u64, Miss> {
        let v = self.live.calls()?;
        self.st().calls = Some(v);
        Ok(v)
    }
    fn still_key(&mut self) -> Result<(String, String, String), Miss> {
        let v = self.live.still_key()?;
        let k = [self.string(&v.0), self.string(&v.1), self.string(&v.2)];
        self.st().still = Some(k);
        Ok(v)
    }
    fn prompt_name(&mut self) -> Result<String, Miss> {
        let v = self.live.prompt_name()?;
        let i = self.string(&v);
        self.st().prompt = Some(i);
        Ok(v)
    }
    fn covers(&mut self, map: &SlotMap) -> Result<bool, Miss> {
        let v = self.live.covers(map)?;
        let m = self.map(map);
        self.st().covers = Some((m, v));
        Ok(v)
    }
    fn slot_map(&mut self) -> Result<Option<SlotMap>, Miss> {
        let v = self.live.slot_map()?;
        let m = v.as_ref().map(|m| self.map(m));
        self.st().slot_map = Some(m);
        Ok(v)
    }
    fn view(&mut self, map: &SlotMap) -> Result<View, Miss> {
        let mut raw = None;
        let f = facts(&self.live.g, map, Some(&mut raw));
        let (current, steps, self_on_stack) = raw.expect("the raw stack");
        let stack = StackRec {
            current: current.as_ref().map(|v| self.json(v)),
            steps: steps.iter().map(|v| self.json(v)).collect(),
            self_on_stack,
        };
        let stack = match self.stacks.get(&stack) {
            Some(i) => *i,
            None => {
                let i = self.rec.stacks.len() as u32;
                self.rec.stacks.push(stack.clone());
                self.stacks.insert(stack, i);
                i
            }
        };
        let pos = match &f.pos {
            Ok(p) => {
                let bytes = position_bytes(p);
                // The bytes must give the position back.
                let back =
                    shared_table_of_bytes(&table_bytes(&p.players)).and_then(|t| position_of_bytes(&bytes, &map.id_rank(), t));
                match back {
                    Ok(b) if comes_back(p, &b, &bytes, map) => {}
                    _ => {
                        self.broken.get_or_insert_with(|| "a position does not come back from its bytes".into());
                    }
                }
                Ok((self.table(&p.players), bytes))
            }
            Err(e) => Err(self.string(e)),
        };
        let v = ViewRec {
            map: self.map(map),
            calls: f.calls,
            collections: f.collections.as_ref().map(|c| *c).map_err(|e| self.string(e)),
            pos,
            stack,
            kickoff: f.kickoff.as_ref().map(|_| ()).map_err(|e| self.string(e)),
            locked: f.pushback_locked,
            dodge: f.dodge_block,
            inducements: f.inducements,
        };
        self.st().view = Some(v);
        Ok(View::of_facts(f, map))
    }
    fn act(&mut self, d: usize) -> Result<(TeamSide, EngineAction), Miss> {
        let (side, action) = self.live.act(d)?;
        let text = serde_json::to_string(&action).unwrap_or_default();
        if !self.strings.contains_key(&text) && serde_json::from_str::<EngineAction>(&text).ok().as_ref() != Some(&action) {
            self.broken.get_or_insert_with(|| format!("an action does not read back: {action:?}"));
        }
        let a = self.string(&text);
        self.st().act = Some((side == TeamSide::Home, a));
        Ok((side, action))
    }
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss> {
        let r = self.live.apply(side, action)?;
        let rec = match &r {
            Ok(()) => Ok(()),
            Err((e, p)) => Err((self.string(e), self.string(p))),
        };
        self.st().apply = Some(rec);
        self.state += 1;
        Ok(r)
    }
}

// ---------------------------------------------------------------------------------------------
// Replay.

thread_local! {
    /// Set while replay code runs: a panic with it set is the replay's own, not the game's.
    pub(crate) static IN_REPLAY: Cell<bool> = const { Cell::new(false) };
}

/// Answers from a recording.
pub(crate) struct Replay {
    rec: GameRec,
    /// The positions of the views, by state.
    positions: Vec<Option<Position>>,
    json: Vec<Option<Value>>,
    actions: HashMap<u32, EngineAction>,
    stack_views: HashMap<(u32, u32, Result<(), u32>, bool), Rc<Result<StackView, String>>>,
    state: usize,
}

impl Replay {
    pub(crate) fn new(rec: GameRec) -> Result<Replay, String> {
        let tables: Vec<&'static TableX> = rec.tables.iter().map(|t| shared_table_of_bytes(t)).collect::<Result<_, _>>()?;
        let ranks: Vec<[u8; SLOTS]> = rec.maps.iter().map(SlotMap::id_rank).collect();
        let mut positions = Vec::with_capacity(rec.states.len());
        for s in &rec.states {
            positions.push(match &s.view {
                Some(ViewRec { pos: Ok((t, bytes)), map, .. }) => Some(position_of_bytes(
                    bytes,
                    ranks.get(*map as usize).ok_or("bad map index")?,
                    tables.get(*t as usize).ok_or("bad table index")?,
                )?),
                _ => None,
            });
        }
        let json = vec![None; rec.strings.len()];
        Ok(Replay { rec, positions, json, actions: HashMap::new(), stack_views: HashMap::new(), state: 0 })
    }

    fn st(&self, what: &str) -> Result<&StateRec, Miss> {
        self.rec.states.get(self.state).ok_or_else(|| Miss(format!("no state {} ({what})", self.state)))
    }

    fn missing(&self, what: &str) -> Miss {
        Miss(format!("state {}: no {what}", self.state))
    }

    fn string(&self, i: u32) -> Result<&str, Miss> {
        self.rec.strings.get(i as usize).map(String::as_str).ok_or_else(|| Miss("bad string index".into()))
    }

    fn map_is(&self, i: u32, map: &SlotMap) -> Result<(), Miss> {
        match self.rec.maps.get(i as usize) {
            Some(m) if m == map => Ok(()),
            _ => Err(Miss(format!("state {}: another slot map", self.state))),
        }
    }

    fn value(&mut self, i: u32) -> Result<Value, Miss> {
        let slot = self.json.get_mut(i as usize).ok_or_else(|| Miss("bad string index".into()))?;
        if slot.is_none() {
            let text = self.rec.strings.get(i as usize).ok_or_else(|| Miss("bad string index".into()))?;
            *slot = Some(serde_json::from_str(text).map_err(|e| Miss(format!("step JSON: {e}")))?);
        }
        Ok(slot.clone().expect("parsed"))
    }

    fn run<T>(&mut self, f: impl FnOnce(&mut Replay) -> Result<T, Miss>) -> Result<T, Miss> {
        IN_REPLAY.with(|c| c.set(true));
        let r = f(self);
        IN_REPLAY.with(|c| c.set(false));
        r
    }
}

impl EngineSide for Replay {
    fn game(&self) -> Option<&GameState> {
        None
    }
    fn over(&mut self) -> Result<(bool, bool), Miss> {
        self.run(|r| r.st("over")?.over.ok_or_else(|| r.missing("game-over answer")))
    }
    fn calls(&mut self) -> Result<u64, Miss> {
        self.run(|r| r.st("calls")?.calls.ok_or_else(|| r.missing("dice count")))
    }
    fn still_key(&mut self) -> Result<(String, String, String), Miss> {
        self.run(|r| {
            let k = r.st("still")?.still.ok_or_else(|| r.missing("state key"))?;
            Ok((r.string(k[0])?.to_string(), r.string(k[1])?.to_string(), r.string(k[2])?.to_string()))
        })
    }
    fn prompt_name(&mut self) -> Result<String, Miss> {
        self.run(|r| {
            let p = r.st("prompt")?.prompt.ok_or_else(|| r.missing("prompt name"))?;
            Ok(r.string(p)?.to_string())
        })
    }
    fn covers(&mut self, map: &SlotMap) -> Result<bool, Miss> {
        self.run(|r| {
            let (m, c) = r.st("covers")?.covers.ok_or_else(|| r.missing("slot map check"))?;
            r.map_is(m, map)?;
            Ok(c)
        })
    }
    fn slot_map(&mut self) -> Result<Option<SlotMap>, Miss> {
        self.run(|r| {
            let m = r.st("slot map")?.slot_map.ok_or_else(|| r.missing("slot map"))?;
            Ok(match m {
                Some(i) => Some(r.rec.maps.get(i as usize).cloned().ok_or_else(|| Miss("bad map index".into()))?),
                None => None,
            })
        })
    }
    fn view(&mut self, map: &SlotMap) -> Result<View, Miss> {
        self.run(|r| {
            let v = r.st("view")?.view.clone().ok_or_else(|| r.missing("view"))?;
            r.map_is(v.map, map)?;
            let pos = match &v.pos {
                Ok(_) => Ok(r.positions[r.state].expect("decoded with the recording")),
                Err(e) => Err(r.string(*e)?.to_string()),
            };
            let collections = match v.collections {
                Ok(c) => Ok(c),
                Err(e) => Err(r.string(e)?.to_string()),
            };
            let key = (v.stack, v.map, v.kickoff, v.locked);
            let stack = match r.stack_views.get(&key) {
                Some(s) => s.clone(),
                None => {
                    let s = r.rec.stacks.get(v.stack as usize).cloned().ok_or_else(|| Miss("bad stack index".into()))?;
                    let current = s.current.map(|i| r.value(i)).transpose()?;
                    let steps = s.steps.iter().map(|i| r.value(*i)).collect::<Result<Vec<_>, _>>()?;
                    let kickoff = match v.kickoff {
                        Ok(()) => Ok(()),
                        Err(e) => Err(r.string(e)?.to_string()),
                    };
                    // The build's own conversion of the engine's JSON.
                    let sv = Rc::new(stack_view(oracle_stack_of((current, steps, s.self_on_stack)), map, &kickoff, v.locked));
                    r.stack_views.insert(key, sv.clone());
                    sv
                }
            };
            Ok(View { pos, calls: v.calls, collections, stack, dodge_block: v.dodge, inducements: v.inducements })
        })
    }
    fn act(&mut self, _d: usize) -> Result<(TeamSide, EngineAction), Miss> {
        self.run(|r| {
            let (home, a) = r.st("act")?.act.ok_or_else(|| r.missing("action"))?;
            let action = match r.actions.get(&a) {
                Some(x) => x.clone(),
                None => {
                    let x: EngineAction = serde_json::from_str(r.string(a)?).map_err(|e| Miss(format!("action JSON: {e}")))?;
                    r.actions.insert(a, x.clone());
                    x
                }
            };
            Ok((if home { TeamSide::Home } else { TeamSide::Away }, action))
        })
    }
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss> {
        self.run(|r| {
            let s = r.st("apply")?;
            // The action must be the recorded one (the runner hands back what `act` gave).
            let (home, a) = s.act.ok_or_else(|| r.missing("action"))?;
            if home != (side == TeamSide::Home) || r.actions.get(&a) != Some(&action) {
                return Err(Miss(format!("state {}: another action applied", r.state)));
            }
            let out = match s.apply.clone().ok_or_else(|| r.missing("apply result"))? {
                Ok(()) => Ok(()),
                Err((e, p)) => Err((r.string(e)?.to_string(), r.string(p)?.to_string())),
            };
            r.state += 1;
            Ok(out)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::position_of;
    use crate::harness::{new_oracle_game, AgentKind, Player};
    use crate::runner::{action_of, compare, diff_game_on, enter, Fast, Ledger, Rules};
    use crate::stack_convert::oracle_stack;
    use ffb_engine::game_engine::GameEngine;
    use ffb_fast::machine::{Fx, Halt};
    use std::time::Instant;

    /// Records one game in memory: the recording and the live ledger.
    fn record(seed: u64, home: &str, away: &str, agent: AgentKind) -> (GameRec, Ledger) {
        let tweak = |_: &GameState, _: usize, a: EngineAction| a;
        let mut rec = Recorder::new(Live::new(seed, home, away, agent, &tweak), "test".into());
        let mut ledger = Ledger::default();
        diff_game_on(seed, &mut rec, &mut ledger).unwrap();
        assert_eq!(rec.broken, None);
        (rec.rec, ledger)
    }

    /// A recording comes back from its bytes as it was, compressed and not, and a replay of it
    /// gives the live game's ledger.
    #[test]
    fn a_recording_round_trips_and_replays_to_the_live_ledger() {
        for (seed, home, away, agent) in [
            (5, "lineman", "lineman", AgentKind::Random),
            (7, "skaven", "dwarf", AgentKind::Heuristic { temp_scale: 1.0 }),
            // A game that stands still: the `Still` keys and the prompt name are recorded.
            (20095, "lizardman", "lizardman", AgentKind::Random),
        ] {
            let (rec, live) = record(seed, home, away, agent);
            assert!(rec.states.len() > 100);
            let bytes = encode(&rec);
            assert_eq!(decode(&bytes).unwrap(), rec);
            let packed = zstd::stream::encode_all(&bytes[..], 3).unwrap();
            assert_eq!(decode(&zstd::stream::decode_all(&packed[..]).unwrap()).unwrap(), rec);
            println!(
                "RECORDING {home} v {away} seed {seed}: states {} raw {} B packed {} B ({} B per state)",
                rec.states.len(),
                bytes.len(),
                packed.len(),
                packed.len() / rec.states.len()
            );
            let mut replay = Replay::new(rec).unwrap();
            let mut ledger = Ledger::default();
            diff_game_on(seed, &mut replay, &mut ledger).unwrap();
            assert_eq!(ledger, live);
        }
    }

    /// A string with every JSON list sorted (text that is not JSON: its characters sorted).
    fn unordered(s: &str) -> String {
        fn sort(v: &mut Value) {
            match v {
                Value::Array(a) => {
                    a.iter_mut().for_each(sort);
                    a.sort_by_key(|x| x.to_string());
                }
                Value::Object(m) => m.values_mut().for_each(sort),
                _ => {}
            }
        }
        match serde_json::from_str::<Value>(s) {
            Ok(mut v) => {
                sort(&mut v);
                v.to_string()
            }
            Err(_) => {
                let mut c: Vec<char> = s.chars().collect();
                c.sort();
                c.into_iter().collect()
            }
        }
    }

    /// A recording with every string replaced by [`unordered`] of it, the strings and the stacks
    /// numbered again in the order the stacks and then the states first name them.
    fn canonical(g: &GameRec) -> GameRec {
        struct C<'g> {
            g: &'g GameRec,
            out: GameRec,
            strings: HashMap<String, u32>,
            stacks: HashMap<StackRec, u32>,
        }
        impl C<'_> {
            fn s(&mut self, i: u32) -> u32 {
                let text = unordered(&self.g.strings[i as usize]);
                if let Some(k) = self.strings.get(&text) {
                    return *k;
                }
                let k = self.out.strings.len() as u32;
                self.out.strings.push(text.clone());
                self.strings.insert(text, k);
                k
            }
            fn e(&mut self, r: Result<(), u32>) -> Result<(), u32> {
                r.map_err(|e| self.s(e))
            }
            fn stack(&mut self, i: u32) -> u32 {
                let st = self.g.stacks[i as usize].clone();
                let st = StackRec {
                    current: st.current.map(|c| self.s(c)),
                    steps: st.steps.iter().map(|x| self.s(*x)).collect(),
                    self_on_stack: st.self_on_stack,
                };
                if let Some(k) = self.stacks.get(&st) {
                    return *k;
                }
                let k = self.out.stacks.len() as u32;
                self.out.stacks.push(st.clone());
                self.stacks.insert(st, k);
                k
            }
        }
        let mut c = C {
            g,
            out: GameRec { identity: g.identity.clone(), tables: g.tables.clone(), maps: g.maps.clone(), ..GameRec::default() },
            strings: HashMap::new(),
            stacks: HashMap::new(),
        };
        for i in 0..g.stacks.len() {
            c.stack(i as u32);
        }
        for st in &g.states {
            let mut st = st.clone();
            st.still = st.still.map(|k| [c.s(k[0]), c.s(k[1]), c.s(k[2])]);
            st.prompt = st.prompt.map(|p| c.s(p));
            st.act = st.act.map(|(h, a)| (h, c.s(a)));
            st.apply = st.apply.map(|r| r.map_err(|(e, p)| (c.s(e), c.s(p))));
            if let Some(v) = st.view.as_mut() {
                v.collections = v.collections.map_err(|e| c.s(e));
                v.pos = v.pos.clone().map_err(|e| c.s(e));
                v.kickoff = c.e(v.kickoff);
                v.stack = c.stack(v.stack);
            }
            c.out.states.push(st);
        }
        c.out
    }

    /// Two recordings of one game are the same but for the order of the lists in some strings
    /// (the engine's hash-map order): the positions, the tables, the slot maps and every answer
    /// are equal, the strings up to the order of their lists. The number of strings of `ra`
    /// that `rb` does not hold.
    fn same_but_list_order(ra: &GameRec, rb: &GameRec, what: &str) -> usize {
        let (ca, cb) = (canonical(ra), canonical(rb));
        assert_eq!(ca.identity, cb.identity, "{what}");
        assert_eq!(ca.tables, cb.tables, "{what}");
        assert_eq!(ca.maps, cb.maps, "{what}");
        if let Some(i) = (0..ca.states.len().min(cb.states.len())).find(|i| ca.states[*i] != cb.states[*i]) {
            let (x, y) = (ca.states[i].clone(), cb.states[i].clone());
            if let (Some(Ok((_, bx))), Some(Ok((_, by)))) = (x.view.map(|v| v.pos), y.view.map(|v| v.pos)) {
                let at: Vec<usize> = (0..bx.len().min(by.len())).filter(|k| bx[*k] != by[*k]).collect();
                assert!(!at.is_empty(), "{what}: state {i}: {:?} vs {:?}", ca.states[i], cb.states[i]);
                panic!("{what}: state {i}: position bytes differ at {at:?}");
            }
            panic!("{what}: state {i}: {:?} vs {:?}", ca.states[i], cb.states[i]);
        }
        assert_eq!(ca.states.len(), cb.states.len(), "{what}");
        assert_eq!(ca.strings, cb.strings, "{what}");
        assert_eq!(ca.stacks, cb.stacks, "{what}");
        assert!(encode(&ca) == encode(&cb), "{what}");
        let held: std::collections::HashSet<&String> = rb.strings.iter().collect();
        ra.strings.iter().filter(|s| !held.contains(s)).count()
    }

    /// Two cache directories recorded from the same games (`FFB_FAST_TWIN_A`, `FFB_FAST_TWIN_B`,
    /// run by hand; B may hold more games): every recording of A is in B, the same bytes, or
    /// (the engine's hash-map order) the same but for the order of the lists in some strings.
    #[test]
    #[ignore]
    fn two_cache_dirs_hold_the_same_recordings() {
        fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    files(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
        let a = std::path::PathBuf::from(std::env::var("FFB_FAST_TWIN_A").expect("FFB_FAST_TWIN_A"));
        let b = std::path::PathBuf::from(std::env::var("FFB_FAST_TWIN_B").expect("FFB_FAST_TWIN_B"));
        let mut fa = Vec::new();
        files(&a, &mut fa);
        fa.sort();
        assert!(!fa.is_empty());
        let (mut same, mut reordered_games, mut reordered_strings) = (0, 0, 0);
        for pa in &fa {
            let pb = b.join(pa.strip_prefix(&a).unwrap());
            let (xa, xb) = (std::fs::read(pa).unwrap(), std::fs::read(&pb).unwrap());
            if xa == xb {
                same += 1;
                continue;
            }
            let ra = decode(&zstd::stream::decode_all(&xa[..]).unwrap()).unwrap();
            let rb = decode(&zstd::stream::decode_all(&xb[..]).unwrap()).unwrap();
            let n = same_but_list_order(&ra, &rb, &pa.display().to_string());
            assert!(n > 0, "{}: other bytes, the same recording", pa.display());
            reordered_games += 1;
            reordered_strings += n;
        }
        println!(
            "TWINS files={} same_bytes={same} list_order_only={reordered_games} (strings in another order: {reordered_strings})",
            fa.len()
        );
    }

    /// Two recordings of the same game are the same bytes, before and after compression (the
    /// positions are written field by field, no padding byte goes in, the move squares in
    /// coordinate order). The one exception is the engine's own: a list the engine builds from
    /// a hash map comes in another order in every run, in an action's JSON (the `player_ids`
    /// of a `playerChoice`) or a prompt's text; such a string is the same up to the order of
    /// its lists, and everything else of the recording is equal ([`same_but_list_order`]).
    #[test]
    fn two_recordings_of_a_game_are_the_same_bytes() {
        for (seed, home, away, agent, same_strings) in [
            (5, "lineman", "lineman", AgentKind::Random, true),
            (7, "skaven", "dwarf", AgentKind::Heuristic { temp_scale: 1.0 }, false),
        ] {
            let ra = record(seed, home, away, agent).0;
            // Another thread, another heap: nothing of the first recording's memory is reused.
            let rb = std::thread::spawn(move || record(seed, home, away, agent).0).join().unwrap();
            let what = format!("{home} v {away} seed {seed}");
            let reordered = same_but_list_order(&ra, &rb, &what);
            println!("SAMEBYTES {what}: strings {} of which in another list order {reordered}", ra.strings.len());
            let a = encode(&ra);
            if same_strings {
                assert_eq!(reordered, 0);
                let b = encode(&rb);
                assert!(a == b);
                let pa = zstd::stream::encode_all(&a[..], 3).unwrap();
                let pb = zstd::stream::encode_all(&b[..], 3).unwrap();
                assert!(pa == pb);
            }
        }
    }

    /// A recording that lacks what the runner asks for is a miss, not an answer: a cut
    /// recording, a missing view, another slot map.
    #[test]
    fn a_recording_that_lacks_an_answer_is_a_miss() {
        let (rec, _) = record(5, "lineman", "lineman", AgentKind::Random);
        let mut cut = rec.clone();
        cut.states.truncate(50);
        let m = diff_game_on(5, &mut Replay::new(cut).unwrap(), &mut Ledger::default()).unwrap_err();
        assert!(m.0.contains("no state 50"), "{m:?}");
        let mut no_view = rec.clone();
        no_view.states[30].view = None;
        let m = diff_game_on(5, &mut Replay::new(no_view).unwrap(), &mut Ledger::default()).unwrap_err();
        assert_eq!(m.0, "state 30: no view");
        // A view recorded with another slot map than the one the runner holds.
        let mut other_map = rec.clone();
        let mut m = other_map.maps[0].clone();
        m.ids[0] = "somebody else".into();
        other_map.maps.push(m);
        let at = other_map.states.iter().position(|s| s.view.is_some()).unwrap() + 20;
        other_map.states[at].view.as_mut().unwrap().map = other_map.maps.len() as u32 - 1;
        let m = diff_game_on(5, &mut Replay::new(other_map).unwrap(), &mut Ledger::default()).unwrap_err();
        assert!(m.0.contains("another slot map"), "{m:?}");
        // Bytes that end early do not decode.
        let bytes = encode(&rec);
        assert!(decode(&bytes[..bytes.len() - 3]).is_err());
        assert!(decode(b"not a recording at all").is_err());
    }

    /// A difference the fast side makes shows in a replay as it shows live: the recording holds
    /// the engine's step JSON, and the payloads are loaded at compare time.
    #[test]
    fn a_replay_compares_with_the_fast_side_of_the_build() {
        let (rec, _) = record(5, "lineman", "lineman", AgentKind::Random);
        // A position of the recording differs from the fast side's: the replay reports it.
        let mut wrong = rec.clone();
        let at = wrong.states.iter().position(|s| s.view.as_ref().is_some_and(|v| v.pos.is_ok())).unwrap() + 40;
        if let Some(ViewRec { calls, .. }) = wrong.states[at].view.as_mut() {
            *calls += 1;
        }
        let mut ledger = Ledger::default();
        diff_game_on(5, &mut Replay::new(wrong).unwrap(), &mut ledger).unwrap();
        assert_eq!(ledger.differences.len(), 1, "{:?}", ledger.differences);
        assert!(ledger.differences[0].contains("dice calls"), "{:?}", ledger.differences);
    }

    /// The key: fixed for a build and an environment, another with another engine variable,
    /// and not with a variable of the fast core.
    #[test]
    fn the_key_covers_the_build_and_the_engine_environment() {
        let a = cache_key();
        assert_eq!(a.len(), 64);
        assert_eq!(a, cache_key());
        assert!(env!("FFB_CACHE_BUILD_KEY").len() == 64);
        // The converted position's types are in the key, the rules are not.
        let fast = env!("FFB_CACHE_KEY_FAST");
        for f in ["state.rs", "board.rs", "players.rs", "props.rs", "enums.rs", "geom.rs", "pstate.rs", "stack.rs", "lib.rs"] {
            assert!(fast.contains(&format!("crates/ffb-fast/src/{f}")), "{f} not in the key: {fast}");
        }
        for f in ["rules.rs", "machine.rs", "fastpath.rs", "steps/"] {
            assert!(!fast.contains(&format!("crates/ffb-fast/src/{f}")), "{f} in the key: {fast}");
        }
        // The compiler is named by the hash of a file of its own (the channel manifest or
        // the binary), not only by name.
        let compiler = env!("FFB_CACHE_KEY_COMPILER");
        assert!(compiler.split(" | ").filter(|l| !l.contains('=')).any(|l| l.len() > 64), "{compiler}");
        println!("KEY compiler: {compiler}");
        // How a run uses the recordings is not in the key; how they are made and read is.
        let bridge = env!("FFB_CACHE_KEY_BRIDGE");
        for f in ["cache.rs", "codec.rs", "convert.rs", "view.rs", "stack_convert.rs", "harness.rs"] {
            assert!(bridge.split(' ').any(|p| p.ends_with(&format!("/src/{f}"))), "{f} not in the key: {bridge}");
        }
        for f in ["cache_run.rs", "runner.rs", "speed.rs", "bin/fast_bench.rs"] {
            assert!(!bridge.split(' ').any(|p| p.ends_with(&format!("/src/{f}"))), "{f} in the key: {bridge}");
        }
    }

    /// Where the time of a live diff decision goes (run by hand, in release).
    #[test]
    #[ignore]
    fn profile_live_diff_decisions() {
        let mut t = [0u128; 8];
        let names = ["agent", "engine apply", "oracle_stack", "position_of", "compare (all)", "enter", "fast apply", "slotmap"];
        let mut decisions = 0u64;
        for (home, away) in [("human", "orc"), ("skaven", "dwarf"), ("ogre", "wood_elf"), ("lizardman", "chaos_chosen")] {
            for (seed, kind) in [(11u64, AgentKind::Random), (12, AgentKind::Heuristic { temp_scale: 1.0 })] {
                let mut g = new_oracle_game(seed, home, away);
                let mut p = Player::new(kind, seed);
                let mut fx = Box::new(Fx::new());
                let mut fast: Option<Fast> = None;
                let mut map: Option<SlotMap> = None;
                for _ in 0..20000 {
                    if g.is_finished() || g.current_prompt().is_none() {
                        break;
                    }
                    decisions += 1;
                    let t0 = Instant::now();
                    if !map.as_ref().is_some_and(|m| m.covers(g.game())) {
                        map = SlotMap::of(g.game()).ok();
                    }
                    let mp = map.as_ref().unwrap();
                    t[7] += t0.elapsed().as_nanos();
                    let t0 = Instant::now();
                    let _ = oracle_stack(&g);
                    t[2] += t0.elapsed().as_nanos();
                    let t0 = Instant::now();
                    let _ = position_of(g.game(), mp);
                    t[3] += t0.elapsed().as_nanos();
                    if let Some(f) = &fast {
                        let t0 = Instant::now();
                        let r = compare(&g, f, mp);
                        t[4] += t0.elapsed().as_nanos();
                        assert!(r.is_ok(), "{r:?}");
                    } else {
                        let t0 = Instant::now();
                        fast = enter(&g, seed, mp).ok();
                        t[5] += t0.elapsed().as_nanos();
                    }
                    let side = g.active_side();
                    let t0 = Instant::now();
                    let action = p.act(&g);
                    t[0] += t0.elapsed().as_nanos();
                    if let Some(f) = fast.as_mut() {
                        let t0 = Instant::now();
                        let h = match action_of(&action, mp) {
                            Some(a) => f.m.apply::<Rules>(&mut f.ctx, a, &mut fx),
                            None => Halt::Empty,
                        };
                        t[6] += t0.elapsed().as_nanos();
                        if !matches!(h, Halt::Decision) {
                            fast = None;
                        }
                    }
                    let t0 = Instant::now();
                    let r = g.apply(side, action);
                    t[1] += t0.elapsed().as_nanos();
                    if r.is_err() {
                        break;
                    }
                }
            }
        }
        println!("PROFILE decisions={decisions}");
        for (n, v) in names.iter().zip(t) {
            println!("PROFILE {n:>14}: {:8.2} us/decision", v as f64 / 1e3 / decisions as f64);
        }
    }
}
