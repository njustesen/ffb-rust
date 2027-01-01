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
//! applying it, and what the engine did in the apply (step runs, skill touches, prompt,
//! reports: the coverage ledger's interval) and before the first decision. The step JSON is
//! turned into fast-core entries (`load_payload`, the masks of `compare`, `rules::ported`) when
//! a view is made, by the build that replays, so a porting round or a tuning round keeps the
//! recordings valid.
//!
//! Two keys (`build.rs`): [`cache_key`] covers the engine's side (the engine, agents, games,
//! the recording; `harness.rs` and this file by their versions `harness::AGENT_VERSION` and
//! [`MAGIC`] since m37 r19, the team files by each game's identity; nothing of the fast core or
//! the conversion) and names the recording's place and
//! identity; [`conv_key`] covers the conversion (`convert.rs`, `codec.rs`, the position's types)
//! and is stored in the recording. A recording with another conversion key is converted again
//! ([`Recorder::rerun`]): the engine plays the recorded actions (no agent), checked against the
//! recording at every state, and the build converts its game.
//!
//! A question the recording cannot answer (a build that asks the engine at another state, or
//! for another fact, or with another slot map) is a [`Miss`]: the game is played live and
//! recorded again. A replay that ends with a difference is played live once more (unless
//! `only`) and the live verdict is kept; a disagreement is counted (`mismatches`).

use crate::codec::{position_bytes, position_of_bytes, table_bytes};
use crate::convert::{diff, position_of, SlotMap};
use crate::harness::AgentKind;
use crate::jobs::{new_oracle_game_with, GameSpec};
use crate::ledger::{report_rows, Interval};
use crate::runner::stack_view;
use crate::stack_convert::{oracle_stack_of, RawStack};
use crate::view::{facts, kickoff_coordinates, prompt_name, EngineSide, Facts, Live, Miss, StackView, Tweak, View};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::game_engine::GameEngine;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::step::GameState;
use ffb_fast::board::SLOTS;
use ffb_fast::players::{Players, TableX};
use ffb_fast::state::Position;
use serde_json::Value;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Mutex;

/// How a run uses the recordings (`cache_run.rs`, not in the key).
pub use crate::cache_run::{Cache, CacheStats};

/// The key of the engine's side of every recording this build makes and reads (the place and
/// the identity of a recording): the sources of the engine, the agents, the games and the
/// recording (`build.rs`, `FFB_CACHE_BUILD_KEY`: nothing of `crates/ffb-fast` and nothing of
/// the conversion), and the engine's environment variables (a path inside this checkout is
/// written relative to it: the data under it is in the build key).
pub fn cache_key() -> String {
    cache_key_with(None)
}

/// [`cache_key`] with one environment variable read as `over` gives it (`Some(None)`: unset),
/// the rest as the process has them. (m37 r19) `cache_run.rs` looks a `--cache-only` miss up
/// under the key of the other `FFB_STARS_DIR` state.
pub(crate) fn cache_key_with(over: Option<(&str, Option<String>)>) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(env!("FFB_CACHE_BUILD_KEY").as_bytes());
    // (m37 r19) The two slow files keyed by a version, not by their text (`build.rs`).
    h.update(format!("\nagent {}\nrecording {}", crate::harness::AGENT_VERSION, String::from_utf8_lossy(MAGIC)).as_bytes());
    // The engine and the harness read these (`FFB_TEAMS_DIR`, `FFB_GAME_OPTIONS`, ...); the
    // fast core's own (`FFB_FAST_*`) do not change what the engine does.
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    if let Some((name, value)) = &over {
        env.retain(|(k, _)| k != name);
        if let Some(v) = value {
            env.push((name.to_string(), v.clone()));
        }
    }
    let mut vars: Vec<(String, String)> = env
        .into_iter()
        .filter(|(k, _)| (k.starts_with("FFB_") || k.starts_with("PARITY_")) && !k.starts_with("FFB_FAST_"))
        .map(|(k, v)| {
            let v = v.replace('\\', "/").replace(&env!("CARGO_MANIFEST_DIR").replace('\\', "/"), "<bridge>");
            (k, v)
        })
        .collect();
    vars.sort();
    for (k, v) in vars {
        h.update(format!("\nenv {k}={v}").as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The key of the conversion a recording holds (the slot maps, the converted positions and
/// their tables as `codec.rs` writes them, the kick-off check): the sources of `convert.rs`,
/// `codec.rs` and the fast-core types they name (`build.rs`, `FFB_CACHE_CONV_KEY`), and the
/// constants the conversion takes from the fast core. A recording with another conversion key
/// is converted again from its engine's side (`Recorder::rerun`), not played live.
pub fn conv_key() -> String {
    use ffb_fast::reroll::named;
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(env!("FFB_CACHE_CONV_KEY").as_bytes());
    // (m38) The recordings embed codec bytes (positions and tables): the codec's format
    // version is in the key, so a recording of another version is reconverted.
    h.update(format!("\ncodec format {}", crate::codec::FORMAT_VERSION).as_bytes());
    h.update(format!("\ntrap doors {:?}", ffb_fast::steps::trap_door::TRAP_DOOR_SQUARES).as_bytes());
    h.update(format!("\nnamed {} {}", named::NONE, named::NO_SOURCE).as_bytes());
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
    /// The engine's open dialog (`View::dialog`): its JSON (index into `GameRec::strings`), or
    /// none, or the error of its conversion.
    dialog: Result<Option<u32>, u32>,
    /// The engine's prompt (`View::prompt`): its JSON (index into `GameRec::strings`), or none,
    /// or the error of its conversion (m33).
    prompt: Result<Option<u32>, u32>,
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
    /// What the engine did in the apply (the coverage ledger's interval).
    interval: Option<IntervalRec>,
}

/// What the engine did in one interval (`ledger::Interval`; strings are indices into
/// `GameRec::strings`): the prompt answered, the step runs by name, the skill touches by name,
/// the reports added (id and the report's JSON).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct IntervalRec {
    prompt: u32,
    steps: Vec<(u32, u64)>,
    skills: Vec<(u32, u64)>,
    reports: Vec<(u32, Option<u32>)>,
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
    /// The conversion key ([`conv_key`]) of the slot maps, positions, tables and kick-off checks.
    pub(crate) conv: String,
    /// What the engine did before the first decision (game construction and pregame).
    pregame: Option<IntervalRec>,
    strings: Vec<String>,
    /// The players' tables of the positions, as bytes (`codec::table_bytes`).
    tables: Vec<Vec<u8>>,
    maps: Vec<SlotMap>,
    stacks: Vec<StackRec>,
    states: Vec<StateRec>,
}

/// FFBDIFF3 (m32): the view carries the engine's open dialog. FFBDIFF4 (m33): and the engine's
/// prompt.
const MAGIC: &[u8; 8] = b"FFBDIFF4";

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
    fn interval(&mut self, iv: &Option<IntervalRec>) {
        let Some(iv) = iv else {
            self.u8(0);
            return;
        };
        self.u8(1);
        self.var(iv.prompt as u64);
        for list in [&iv.steps, &iv.skills] {
            self.var(list.len() as u64);
            for (k, n) in list {
                self.var(*k as u64);
                self.var(*n);
            }
        }
        self.var(iv.reports.len() as u64);
        for (id, json) in &iv.reports {
            self.var(*id as u64);
            // The JSON's index + 1, 0 for none.
            self.var(json.map_or(0, |j| j as u64 + 1));
        }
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
    fn interval(&mut self) -> Result<Option<IntervalRec>, String> {
        if self.u8()? == 0 {
            return Ok(None);
        }
        let mut iv = IntervalRec { prompt: self.ix()?, ..IntervalRec::default() };
        for i in 0..2 {
            let mut list = Vec::new();
            for _ in 0..self.var()? {
                list.push((self.ix()?, self.var()?));
            }
            if i == 0 {
                iv.steps = list;
            } else {
                iv.skills = list;
            }
        }
        for _ in 0..self.var()? {
            let id = self.ix()?;
            let json = match self.ix()? {
                0 => None,
                j => Some(j - 1),
            };
            iv.reports.push((id, json));
        }
        Ok(Some(iv))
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
    w.bytes(g.conv.as_bytes());
    w.interval(&g.pregame);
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
            s.interval.is_some(),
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
            for x in [&v.dialog, &v.prompt] {
                w.res(x, |w, d| match d {
                    Some(i) => {
                        w.u8(1);
                        w.var(*i as u64);
                    }
                    None => w.u8(0),
                });
            }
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
        if s.interval.is_some() {
            w.interval(&s.interval);
        }
    }
    w.0
}

pub(crate) fn decode(b: &[u8]) -> Result<GameRec, String> {
    if b.len() < MAGIC.len() || &b[..MAGIC.len()] != MAGIC {
        return Err("not a recording".into());
    }
    let mut r = R { b, at: MAGIC.len() };
    let mut g = GameRec { identity: r.str()?, conv: r.str()?, pregame: r.interval()?, ..GameRec::default() };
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
            let mut opt_ix = || {
                r.res(|r| {
                    Ok(match r.u8()? {
                        1 => Some(r.ix()?),
                        0 => None,
                        _ => return Err("bad tag".to_string()),
                    })
                })
            };
            let dialog = opt_ix()?;
            let prompt = opt_ix()?;
            s.view = Some(ViewRec {
                map,
                calls,
                collections,
                pos,
                stack,
                kickoff,
                locked: f & 1 != 0,
                dodge: f & 2 != 0,
                inducements: f & 4 != 0,
                dialog,
                prompt,
            });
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
        if has(9) {
            s.interval = r.interval()?;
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
    let (t, r) = crate::codec::table_of_bytes(b)?;
    // (m37 r18 step 4) The grant list is the position's bytes.
    let t = crate::convert::keep_table(&t, &r)?;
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
        && back.players.canon() == p.players.canon()
        && back.board.check().is_ok()
        && diff(p, back, map) == diff(p, p, map)
        && position_bytes(back) == bytes
}

// ---------------------------------------------------------------------------------------------
// Recording.

/// The live engine with everything the runner asks it written down.
///
/// With a script ([`Recorder::rerun`]) the agent does not play: the actions are the script's
/// (an older recording of the same engine's side, `cache_key`), the engine plays them again
/// and the build converts its game with its own code (the slot maps, positions, kick-off
/// checks); the step JSON, the collections stream and the coaches' settings are taken from the
/// script. Every dice count, game-over answer, side and apply result is checked against the
/// script: a difference is a [`Miss`] ("the engine re-run left the recording").
pub(crate) struct Recorder<'t> {
    live: Live<'t>,
    pub(crate) rec: GameRec,
    strings: HashMap<String, u32>,
    tables: HashMap<Vec<u8>, u32>,
    stacks: HashMap<StackRec, u32>,
    /// The number of applies so far (the state the answers are about).
    pub(crate) state: usize,
    /// Why the recording cannot be kept (a value that does not come back from its bytes).
    pub(crate) broken: Option<String>,
    reports_seen: usize,
    script: Option<Script>,
}

/// The older recording a re-run plays (`Recorder::rerun`).
struct Script {
    rec: GameRec,
    json: HashMap<u32, Value>,
    actions: HashMap<u32, EngineAction>,
}

impl<'t> Recorder<'t> {
    pub(crate) fn new(live: Live<'t>, identity: String) -> Recorder<'t> {
        ffb_model::skill_touch::set_enabled(true);
        let reports_seen = live.g.game().report_list.get_reports().len();
        Recorder {
            live,
            rec: GameRec { identity, conv: conv_key(), ..GameRec::default() },
            strings: HashMap::new(),
            tables: HashMap::new(),
            stacks: HashMap::new(),
            state: 0,
            broken: None,
            reports_seen,
            script: None,
        }
    }

    /// The live engine of a job with its agent, recorded from its construction on: the pregame's
    /// step runs, skill touches and reports are kept (as `ledger::diff_game_ledger` counts them).
    pub(crate) fn start(seed: u64, spec: &GameSpec, agent: AgentKind, tweak: Tweak<'t>, identity: String) -> Recorder<'t> {
        ffb_model::skill_touch::set_enabled(true);
        let _ = ffb_engine::step::take_step_counts();
        let _ = ffb_model::skill_touch::take();
        let g = new_oracle_game_with(seed, spec, &[]);
        let steps = ffb_engine::step::take_step_counts();
        let skills = ffb_model::skill_touch::take();
        // (`view::Live` builds its own game from two names: the lineman game, given the job's.)
        let mut live = Live::new(seed, "lineman", "lineman", agent, tweak);
        live.g = g;
        let _ = ffb_engine::step::take_step_counts();
        let _ = ffb_model::skill_touch::take();
        let mut r = Recorder::new(live, identity);
        r.reports_seen = 0;
        let reports = r.new_reports();
        let pre = r.interval_rec("", steps, skills, reports);
        r.rec.pregame = Some(pre);
        r
    }

    /// [`Recorder::start`] playing the actions of `old` instead of the agent's.
    pub(crate) fn rerun(seed: u64, spec: &GameSpec, agent: AgentKind, tweak: Tweak<'t>, old: GameRec) -> Recorder<'t> {
        let mut r = Recorder::start(seed, spec, agent, tweak, old.identity.clone());
        r.script = Some(Script { rec: old, json: HashMap::new(), actions: HashMap::new() });
        r
    }

    /// The reports added since the last call: (id, the report's JSON), as string indices.
    fn new_reports(&mut self) -> Vec<(u32, Option<u32>)> {
        let mut found: Vec<(String, Option<String>)> = Vec::new();
        {
            let reports = self.live.g.game().report_list.get_reports();
            for r in &reports[self.reports_seen.min(reports.len())..] {
                found.push((r.get_id().get_name().to_string(), r.to_json().map(|v| v.to_string())));
            }
            self.reports_seen = reports.len();
        }
        found.into_iter().map(|(id, json)| (self.string(&id), json.map(|j| self.string(&j)))).collect()
    }

    fn interval_rec(
        &mut self,
        prompt: &str,
        steps: HashMap<String, u32>,
        skills: Vec<(ffb_model::enums::SkillId, u64)>,
        reports: Vec<(u32, Option<u32>)>,
    ) -> IntervalRec {
        let mut steps: Vec<(String, u32)> = steps.into_iter().collect();
        steps.sort();
        let steps = steps.into_iter().map(|(k, n)| (self.string(&k), n as u64)).collect();
        let skills = skills.into_iter().map(|(id, n)| (self.string(&format!("{id:?}")), n)).collect();
        IntervalRec { prompt: self.string(prompt), steps, skills, reports }
    }

    /// The script's state at the current state, when re-running.
    fn script_state(&self) -> Option<&StateRec> {
        self.script.as_ref().and_then(|s| s.rec.states.get(self.state))
    }

    fn left(&self, what: &str) -> Miss {
        Miss(format!("state {}: the engine re-run left the recording ({what})", self.state))
    }

    /// The script's JSON value of a string.
    fn script_value(&mut self, i: u32) -> Result<Value, Miss> {
        let s = self.script.as_mut().expect("a script");
        if let Some(v) = s.json.get(&i) {
            return Ok(v.clone());
        }
        let text = s.rec.strings.get(i as usize).ok_or_else(|| Miss("bad string index".into()))?;
        let v: Value = serde_json::from_str(text).map_err(|e| Miss(format!("step JSON: {e}")))?;
        s.json.insert(i, v.clone());
        Ok(v)
    }

    /// The facts of a view in a re-run: the conversion of the engine's game by this build, the
    /// step JSON and the engine facts of the script (the dice count checked). `None` when the
    /// script has no view here (the facts are then made live).
    fn script_facts(&mut self, map: &SlotMap) -> Result<Option<(Facts, RawStack, Vec<String>)>, Miss> {
        let Some(v) = self.script_state().and_then(|s| s.view.clone()) else { return Ok(None) };
        if v.calls != self.live.g.rng_call_count() {
            return Err(self.left("dice count"));
        }
        let script = self.script.as_ref().expect("a script");
        let s = script.rec.stacks.get(v.stack as usize).cloned().ok_or_else(|| Miss("bad stack index".into()))?;
        let mut texts = Vec::new();
        for i in s.current.iter().chain(s.steps.iter()) {
            texts.push(script.rec.strings.get(*i as usize).cloned().ok_or_else(|| Miss("bad string index".into()))?);
        }
        let collections = match v.collections {
            Ok(c) => Ok(c),
            Err(e) => Err(script.rec.strings.get(e as usize).cloned().ok_or_else(|| Miss("bad string index".into()))?),
        };
        let dialog = match v.dialog {
            Ok(Some(i)) => Ok(Some(self.script_value(i)?)),
            Ok(None) => Ok(None),
            Err(e) => Err(script.rec.strings.get(e as usize).cloned().ok_or_else(|| Miss("bad string index".into()))?),
        };
        let script = self.script.as_ref().expect("a script");
        let prompt = match v.prompt {
            Ok(Some(i)) => Ok(Some(self.script_value(i)?)),
            Ok(None) => Ok(None),
            Err(e) => Err(script.rec.strings.get(e as usize).cloned().ok_or_else(|| Miss("bad string index".into()))?),
        };
        let current = s.current.map(|i| self.script_value(i)).transpose()?;
        let steps = s.steps.iter().map(|i| self.script_value(*i)).collect::<Result<Vec<_>, _>>()?;
        let raw: RawStack = (current, steps, s.self_on_stack);
        let os = oracle_stack_of(raw.clone());
        let g = self.live.g.game();
        let kickoff = match &os {
            Ok(os) => os.steps.iter().chain(os.current.iter()).try_for_each(|s| kickoff_coordinates(s, g)),
            Err(_) => Ok(()),
        };
        let f = Facts {
            pos: position_of(g, map),
            calls: v.calls,
            collections,
            os,
            kickoff,
            pushback_locked: v.locked,
            dodge_block: v.dodge,
            inducements: v.inducements,
            dialog,
            prompt,
        };
        Ok(Some((f, raw, texts)))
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
        if self.script_state().and_then(|s| s.over).is_some_and(|o| o != v) {
            return Err(self.left("game over"));
        }
        self.st().over = Some(v);
        Ok(v)
    }
    fn calls(&mut self) -> Result<u64, Miss> {
        let v = self.live.calls()?;
        if self.script_state().and_then(|s| s.calls).is_some_and(|c| c != v) {
            return Err(self.left("dice count"));
        }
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
        let scripted = match self.script.is_some() {
            true => self.script_facts(map)?,
            false => None,
        };
        let (f, stack) = match scripted {
            Some((f, (current, _, self_on_stack), texts)) => {
                // The script's texts as they are (they read back: they were read).
                let mut ix: Vec<u32> = texts.iter().map(|t| self.string(t)).collect();
                let current = current.map(|_| ix.remove(0));
                (f, StackRec { current, steps: ix, self_on_stack })
            }
            None => {
                let mut raw = None;
                let f = facts(&self.live.g, map, Some(&mut raw));
                let (current, steps, self_on_stack) = raw.expect("the raw stack");
                let stack = StackRec {
                    current: current.as_ref().map(|v| self.json(v)),
                    steps: steps.iter().map(|v| self.json(v)).collect(),
                    self_on_stack,
                };
                (f, stack)
            }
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
                    shared_table_of_bytes(&table_bytes(&p.players)).and_then(|t| position_of_bytes(&bytes, &map.id_rank(), t).map_err(String::from));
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
        let dialog = match &f.dialog {
            Ok(Some(d)) => Ok(Some(self.json(d))),
            Ok(None) => Ok(None),
            Err(e) => Err(self.string(e)),
        };
        let prompt = match &f.prompt {
            Ok(Some(d)) => Ok(Some(self.json(d))),
            Ok(None) => Ok(None),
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
            dialog,
            prompt,
        };
        self.st().view = Some(v);
        Ok(View::of_facts(f, map))
    }
    fn act(&mut self, d: usize) -> Result<(TeamSide, EngineAction), Miss> {
        if self.script.is_some() {
            // The script's action; the engine must ask the same side.
            let (home, a) = self.script_state().and_then(|s| s.act).ok_or_else(|| self.left("no action"))?;
            let side = if home { TeamSide::Home } else { TeamSide::Away };
            if self.live.g.active_side() != side {
                return Err(self.left("side"));
            }
            let s = self.script.as_mut().expect("a script");
            let action = match s.actions.get(&a) {
                Some(x) => x.clone(),
                None => {
                    let text = s.rec.strings.get(a as usize).ok_or_else(|| Miss("bad string index".into()))?;
                    let x: EngineAction = serde_json::from_str(text).map_err(|e| Miss(format!("action JSON: {e}")))?;
                    s.actions.insert(a, x.clone());
                    x
                }
            };
            let text = s.rec.strings[a as usize].clone();
            let a = self.string(&text);
            self.st().act = Some((home, a));
            return Ok((side, action));
        }
        // The agent's look-ahead is not the game's: its step runs and skill touches are dropped.
        let _ = ffb_engine::step::take_step_counts();
        let (side, action) = {
            let _quiet = ffb_model::skill_touch::suppress();
            self.live.act(d)?
        };
        let _ = ffb_engine::step::take_step_counts();
        let text = serde_json::to_string(&action).unwrap_or_default();
        if !self.strings.contains_key(&text) && serde_json::from_str::<EngineAction>(&text).ok().as_ref() != Some(&action) {
            self.broken.get_or_insert_with(|| format!("an action does not read back: {action:?}"));
        }
        let a = self.string(&text);
        self.st().act = Some((side == TeamSide::Home, a));
        Ok((side, action))
    }
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss> {
        let prompt = prompt_name(&self.live.g);
        let _ = ffb_engine::step::take_step_counts();
        let _ = ffb_model::skill_touch::take();
        let before = set_counts(self.live.g.game());
        let r = self.live.apply(side, action)?;
        let mut reports = self.new_reports();
        // The inducement rows of [`inducement_rows`] (bought and used inducements, from the
        // sets, not from the reports), kept as reports named INDUCEMENT_ROW.
        for (_, id) in inducement_rows(&before, &set_counts(self.live.g.game())) {
            reports.push((self.string(INDUCEMENT_ROW), Some(self.string(&id))));
        }
        let steps = ffb_engine::step::take_step_counts();
        let skills = ffb_model::skill_touch::take();
        let rec = match &r {
            Ok(()) => Ok(()),
            Err((e, p)) => Err((self.string(e), self.string(p))),
        };
        if let Some(want) = self.script_state().and_then(|s| s.apply.clone()) {
            let script = &self.script.as_ref().expect("a script").rec;
            let text = |i: u32| script.strings.get(i as usize).cloned().unwrap_or_default();
            let same = match (&want, &r) {
                (Ok(()), Ok(())) => true,
                (Err((e, p)), Err((le, lp))) => text(*e) == *le && text(*p) == *lp,
                _ => false,
            };
            if !same {
                return Err(self.left("apply"));
            }
        }
        let iv = self.interval_rec(&prompt, steps, skills, reports);
        let st = self.st();
        st.apply = Some(rec);
        st.interval = Some(iv);
        self.state += 1;
        Ok(r)
    }
}

// ---------------------------------------------------------------------------------------------
// The engine's work (the coverage ledger) and the engine's answers of a recording.

/// The report name under which a recording keeps an inducement row of the coverage ledger
/// ([`inducement_rows`]), the row's id as its "JSON". No report has this name.
const INDUCEMENT_ROW: &str = "\u{1}inducementRow";

/// Both teams' inducement sets: (team, type, value, uses), and the stars on the rosters.
pub(crate) type SetCounts = (Vec<(usize, String, i32, i32)>, usize);

pub(crate) fn set_counts(g: &ffb_model::model::game::Game) -> SetCounts {
    let mut v = Vec::new();
    for (t, td) in [&g.turn_data_home, &g.turn_data_away].into_iter().enumerate() {
        for i in td.inducement_set.get_inducements() {
            v.push((t, i.type_id.clone(), i.value, i.uses));
        }
    }
    let stars = [&g.turn_data_home, &g.turn_data_away].iter().map(|td| td.inducement_set.get_star_player_position_ids().len()).sum();
    (v, stars)
}

/// The itemised inducement rows of one interval: each type whose count went up (bought) or
/// whose uses went up (used), once per unit, under the id of the denominator
/// (`data/inducements/bb2025_inducements.json`, [`ledger_id`]). A hired star is the set's
/// `starPlayers` count (one row a star, as `starPlayer`); the stars on the rosters are not
/// counted again. A recording keeps these rows with its reports (`INDUCEMENT_ROW`), which is
/// why they are here, in the slow key's files, and not in `ledger.rs`, which counts them. The
/// rows are sorted: the engine's inducement set iterates in an order that changes from process
/// to process, and a recording must equal the live game's rows (`--cache-confirm`).
pub(crate) fn inducement_rows(before: &SetCounts, after: &SetCounts) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (t, id, value, uses) in &after.0 {
        let (v0, u0) = before.0.iter().find(|(t0, id0, _, _)| t0 == t && id0 == id).map(|b| (b.2, b.3)).unwrap_or((0, 0));
        for _ in 0..(value - v0).max(0) + (uses - u0).max(0) {
            out.push(("inducement", ledger_id(id).to_string()));
        }
    }
    out.sort();
    out
}

/// The denominator's id of an inducement type: the set's type ids `biasedRef`,
/// `bloodweiserBabes` and `starPlayers` are `biasedReferee`, `bloodweiserKegs` and `starPlayer`
/// there; every other id is the same.
pub fn ledger_id(type_id: &str) -> &str {
    match type_id {
        "biasedRef" => "biasedReferee",
        "bloodweiserBabes" => "bloodweiserKegs",
        "starPlayers" => "starPlayer",
        other => other,
    }
}

/// What the engine did before the first decision and in the first `applied` intervals, as the
/// coverage ledger counts it (`ledger::account`); `Err` when the recording does not hold it.
pub(crate) fn engine_work(rec: &GameRec, applied: usize) -> Result<(Interval, Vec<Interval>), String> {
    let s = |i: u32| rec.strings.get(i as usize).ok_or_else(|| "bad string index".to_string());
    let interval = |iv: &IntervalRec, d: usize| -> Result<Interval, String> {
        let mut reports = Vec::new();
        for (id, json) in &iv.reports {
            if s(*id)? == INDUCEMENT_ROW {
                let id = (*json).ok_or("an inducement row without its id")?;
                reports.push(("inducement", s(id)?.clone()));
                continue;
            }
            let v = match json {
                Some(j) => Some(serde_json::from_str::<Value>(s(*j)?).map_err(|e| format!("report JSON: {e}"))?),
                None => None,
            };
            report_rows(s(*id)?, v.as_ref(), &mut reports);
        }
        Ok(Interval {
            d,
            steps: iv.steps.iter().map(|(k, n)| Ok((s(*k)?.clone(), *n as u32))).collect::<Result<_, String>>()?,
            skills: iv.skills.iter().map(|(k, n)| Ok((s(*k)?.clone(), *n))).collect::<Result<_, String>>()?,
            prompt: s(iv.prompt)?.clone(),
            reports,
        })
    };
    let pre = interval(rec.pregame.as_ref().ok_or("no pregame work")?, 0)?;
    let mut out = Vec::with_capacity(applied);
    for d in 0..applied {
        let iv = rec.states.get(d).and_then(|st| st.interval.as_ref()).ok_or_else(|| format!("state {d}: no engine work"))?;
        out.push(interval(iv, d)?);
    }
    Ok((pre, out))
}

/// A JSON text with every list sorted (the engine builds some lists from hash maps).
fn unordered_json(text: &str) -> String {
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
    match serde_json::from_str::<Value>(text) {
        Ok(mut v) => {
            sort(&mut v);
            v.to_string()
        }
        Err(_) => text.to_string(),
    }
}

/// The engine's answers of the first `n` states of a recording, in its own terms and up to the
/// order of the engine's hash-map lists: game over, dice counts, side and action, apply result,
/// the step JSON, the collections stream, the pushback lock, the coaches' settings, the
/// interval's work, by state and field. (`Cache::confirm` compares a recording with a live
/// one, the fields both hold.)
pub(crate) fn engine_answers(rec: &GameRec) -> Vec<BTreeMap<&'static str, String>> {
    let s = |i: u32| rec.strings.get(i as usize).map(String::as_str).unwrap_or("?");
    rec.states
        .iter()
        .map(|st| {
            let mut out = BTreeMap::new();
            if let Some(o) = st.over {
                out.insert("over", format!("{o:?}"));
            }
            if let Some(c) = st.calls {
                out.insert("calls", c.to_string());
            }
            if let Some((home, a)) = st.act {
                out.insert("act", format!("{home} {}", unordered_json(s(a))));
            }
            if let Some(r) = &st.apply {
                out.insert("apply", format!("{:?}", r.as_ref().map_err(|(e, p)| (s(*e), s(*p)))));
            }
            if let Some(v) = &st.view {
                let stack = rec.stacks.get(v.stack as usize);
                let steps: Vec<String> = stack
                    .map(|k| k.current.iter().chain(k.steps.iter()).map(|i| unordered_json(s(*i))).collect())
                    .unwrap_or_default();
                out.insert(
                    "view",
                    format!(
                        "calls {} collections {:?} locked {} dodge {} inducements {} stack {:?} {:?} dialog {:?} prompt {:?}",
                        v.calls,
                        v.collections.as_ref().map_err(|e| s(*e)),
                        v.locked,
                        v.dodge,
                        v.inducements,
                        stack.map(|k| (k.current.is_some(), k.self_on_stack)),
                        steps,
                        v.dialog.as_ref().map(|d| d.map(|i| unordered_json(s(i)))).map_err(|e| s(*e)),
                        v.prompt.as_ref().map(|d| d.map(|i| unordered_json(s(i)))).map_err(|e| s(*e))
                    ),
                );
            }
            if let Some(iv) = &st.interval {
                let mut skills: Vec<(&str, u64)> = iv.skills.iter().map(|(k, n)| (s(*k), *n)).collect();
                skills.sort();
                out.insert(
                    "work",
                    format!(
                        "{} {:?} {:?} {:?}",
                        s(iv.prompt),
                        iv.steps.iter().map(|(k, n)| (s(*k), *n)).collect::<Vec<_>>(),
                        skills,
                        iv.reports.iter().map(|(id, j)| (s(*id), j.map(|j| unordered_json(s(j))))).collect::<Vec<_>>()
                    ),
                );
            }
            out
        })
        .collect()
}

/// The first engine answer two recordings both hold and give differently (state, field), and
/// whether `rec` holds every state `live` reached.
pub(crate) fn first_engine_difference(rec: &GameRec, live: &GameRec) -> Option<String> {
    let (a, b) = (engine_answers(rec), engine_answers(live));
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        for (k, v) in x {
            if let Some(w) = y.get(k) {
                if v != w {
                    return Some(format!("state {i} {k}: recorded {v} live {w}"));
                }
            }
        }
    }
    if a.len() < b.len() {
        return Some(format!("the recording ends at state {} of {}", a.len(), b.len()));
    }
    None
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

    pub(crate) fn rec(&self) -> &GameRec {
        &self.rec
    }

    /// The number of applies replayed.
    pub(crate) fn applied(&self) -> usize {
        self.state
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
            let dialog = match v.dialog {
                Ok(Some(i)) => Ok(Some(r.value(i)?)),
                Ok(None) => Ok(None),
                Err(e) => Err(r.string(e)?.to_string()),
            };
            let prompt = match v.prompt {
                Ok(Some(i)) => Ok(Some(r.value(i)?)),
                Ok(None) => Ok(None),
                Err(e) => Err(r.string(e)?.to_string()),
            };
            Ok(View { pos, calls: v.calls, collections, stack, dodge_block: v.dodge, inducements: v.inducements, dialog, prompt })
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

/// (F17.1) The reports of an apply, for the report comparison (`reports.rs`): the live
/// engine's report list (recording), the interval the recording keeps (replay). A read of what
/// is there; nothing a recording keeps changes.
impl crate::reports::ReportSide for Recorder<'_> {
    fn report_mark(&self) -> usize {
        crate::reports::ReportSide::report_mark(&self.live)
    }
    fn reports_since(&mut self, mark: usize) -> Result<Vec<crate::reports::EngineReport>, Miss> {
        Ok(crate::reports::live_reports_since(&self.live.g, mark))
    }
}

impl crate::reports::ReportSide for Replay {
    /// The state of the next apply.
    fn report_mark(&self) -> usize {
        self.state
    }
    /// The reports of the interval of state `mark` (the inducement rows are not reports).
    fn reports_since(&mut self, mark: usize) -> Result<Vec<crate::reports::EngineReport>, Miss> {
        let iv = self.rec.states.get(mark).and_then(|s| s.interval.as_ref()).ok_or_else(|| Miss(format!("state {mark}: no engine work")))?;
        let mut out = Vec::with_capacity(iv.reports.len());
        for (id, json) in &iv.reports {
            let id = self.string(*id)?.to_string();
            if id == INDUCEMENT_ROW {
                continue;
            }
            let v = match json {
                Some(j) => Some(serde_json::from_str::<Value>(self.string(*j)?).map_err(|e| Miss(format!("report JSON: {e}")))?),
                None => None,
            };
            out.push((id, v));
        }
        Ok(out)
    }
}

/// A recording whose engine's side is not the engine's: the dice count of the view at `at`.
#[cfg(test)]
pub(crate) fn tamper_calls(rec: &mut GameRec, at: usize) {
    rec.states[at].view.as_mut().expect("a view").calls += 1;
}

/// A recording whose engine's side is not the engine's: a step count of an interval (which the
/// replay of a game does not read).
#[cfg(test)]
pub(crate) fn tamper_work(rec: &mut GameRec) {
    let iv = rec.states.iter_mut().find_map(|s| s.interval.as_mut().filter(|iv| !iv.steps.is_empty())).expect("work");
    iv.steps[0].1 += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{new_oracle_game, Player};
    use crate::runner::{action_of, compare, diff_game_on, enter, Fast, Ledger, Rules};
    use crate::stack_convert::oracle_stack;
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

    /// (m37 r18) A game whose position holds both entries of the grant list (a tracked grant
    /// made while a Wisdom grant is held: `harnessForce=wisdomgrant` with Grombrindal and the
    /// tracked skills of `data/teams_grants`) is kept (step 4: the grant list comes back from
    /// the position's bytes, its last four) and replays to the live ledger.
    #[test]
    fn a_game_with_both_grant_entries_is_kept_and_replays_equal() {
        let spec = GameSpec {
            home: crate::jobs::Side::parse("human+star.grombrindal@data/teams_grants").unwrap(),
            away: crate::jobs::Side::parse("orc_sk").unwrap(),
            opts: vec![(crate::forced::KEY.into(), format!("wisdomgrant+skillecho@{}", crate::forced::VERSION))],
        };
        let forces = crate::forced::forces(&spec);
        let tweak = move |g: &GameState, _: usize, a: EngineAction| crate::forced::apply(forces, g, a);
        let both = |rec: &GameRec| {
            let no = ffb_fast::board::NO_SLOT;
            rec.states
                .iter()
                .filter_map(|s| s.view.as_ref().and_then(|v| v.pos.as_ref().ok()))
                .filter(|(_, b)| b.len() >= 4 && b[b.len() - 4] != no && b[b.len() - 2] != no)
                .count()
        };
        let mut found = None;
        // (The heuristic agent puts Grombrindal next to his team-mates; the random one did not
        // declare Wisdom in ten games.)
        for seed in 1..=10u64 {
            let mut rec = Recorder::start(seed, &spec, AgentKind::Heuristic { temp_scale: 1.0 }, &tweak, "test".into());
            let mut live = Ledger::default();
            diff_game_on(seed, &mut rec, &mut live).unwrap();
            assert_eq!(rec.broken, None, "seed {seed}");
            let rec = std::mem::take(&mut rec.rec);
            if both(&rec) > 0 {
                found = Some((seed, rec, live));
                break;
            }
        }
        let (seed, rec, live) = found.expect("a game with both grant entries in seeds 1..=10");
        println!("BOTH ENTRIES seed {seed}: {} positions with both", both(&rec));
        let rec = decode(&encode(&rec)).unwrap();
        let mut replay = Replay::new(rec).unwrap();
        let mut ledger = Ledger::default();
        diff_game_on(seed, &mut replay, &mut ledger).unwrap();
        assert_eq!(ledger, live);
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

    /// The keys: the engine's side (the place and identity of a recording) covers the engine,
    /// the agents, the games and the recording, nothing of the fast core and nothing of the
    /// conversion; the conversion key covers `convert.rs`, `codec.rs` and the converted
    /// position's types, not the fast core's rules.
    #[test]
    fn the_keys_cover_the_engine_side_and_the_conversion_apart() {
        // (12-30) Pinned, and the lock held across the two reads (`cache_run::pinned_env`).
        let _env = crate::cache_run::pinned_env();
        let a = cache_key();
        assert_eq!(a.len(), 64);
        assert_eq!(a, cache_key());
        assert_eq!(conv_key().len(), 64);
        assert!(env!("FFB_CACHE_BUILD_KEY").len() == 64);
        assert!(env!("FFB_CACHE_CONV_KEY").len() == 64);
        assert_eq!(env!("FFB_CACHE_KEY_SLOW_FAST"), "", "the slow key holds fast-core files");
        let slow = env!("FFB_CACHE_KEY_BRIDGE");
        let names = |list: &'static str| list.split(' ').map(|p| p.rsplit("/src/").next().unwrap_or(p)).collect::<Vec<_>>();
        for f in ["view.rs", "stack_convert.rs", "jobs.rs"] {
            assert!(names(slow).contains(&f), "{f} not in the slow key: {slow}");
        }
        // (m37 r19) `harness.rs` and `cache.rs` are keyed by their versions
        // (`the_unkeyed_slow_files_match_their_versions`); the team directories by the game.
        for f in ["convert.rs", "codec.rs", "enum_maps.rs", "cache_run.rs", "runner.rs", "speed.rs", "bin/fast_bench.rs", "ledger.rs", "harness.rs", "cache.rs"] {
            assert!(!names(slow).contains(&f), "{f} in the slow key: {slow}");
        }
        // The converted position's types are in the conversion key, the rules are not.
        let conv = env!("FFB_CACHE_KEY_CONV");
        println!("KEY conversion: {conv}");
        println!("KEY conversion hash: {} slow: {}", env!("FFB_CACHE_CONV_KEY"), env!("FFB_CACHE_BUILD_KEY"));
        for f in ["convert.rs", "codec.rs", "enum_maps.rs"] {
            assert!(conv.contains(&format!("ffb-fast-bridge/src/{f}")), "{f} not in the conversion key: {conv}");
        }
        for f in ["state.rs", "board.rs", "players.rs", "props.rs", "enums.rs", "geom.rs", "pstate.rs", "lib.rs"] {
            assert!(conv.contains(&format!("crates/ffb-fast/src/{f}")), "{f} not in the conversion key: {conv}");
        }
        // The stack conversion (`stack.rs` entries, `runner::stack_view`) runs at replay.
        for f in ["crates/ffb-fast/src/stack.rs", "crates/ffb-fast/src/rules.rs", "crates/ffb-fast/src/machine.rs", "crates/ffb-fast/src/fastpath.rs", "crates/ffb-fast/src/steps/", "ffb-fast-bridge/src/runner.rs"] {
            assert!(!conv.contains(f), "{f} in the conversion key: {conv}");
        }
        // The compiler is named by the hash of a file of its own (the channel manifest or
        // the binary), not only by name.
        let compiler = env!("FFB_CACHE_KEY_COMPILER");
        assert!(compiler.split(" | ").filter(|l| !l.contains('=')).any(|l| l.len() > 64), "{compiler}");
        println!("KEY compiler: {compiler}");
    }

    /// (m37 r19) `harness.rs` and `cache.rs` are in the cache key by a version
    /// (`harness::AGENT_VERSION`, [`MAGIC`]), not by their text (`build.rs` `SLOW_FILES`). Any
    /// edit of either (outside its test module) fails this test until its pair is updated:
    /// bump the version when the engine's side of a recorded game can change (an agent's
    /// answer, a team or setup, what a recording keeps, the inducement rows), then put the new
    /// hash here; for an edit that cannot, the hash alone.
    #[test]
    fn the_unkeyed_slow_files_match_their_versions() {
        assert_eq!(
            (crate::harness::AGENT_VERSION, env!("FFB_CACHE_GUARD_HARNESS")),
            (1, "0546e4f62c693ea1"),
            "harness.rs changed: bump AGENT_VERSION if the engine's side can change, then update the pair"
        );
        assert_eq!(
            (&MAGIC[..], env!("FFB_CACHE_GUARD_CACHE")),
            // r19: `cache_key_with` split out of `cache_key` (the same key, no recording change).
            // m37 r18 step 3b: `comes_back` compares the players' forms and zap entries
            // (`Players::canon`; a check of the decode, no recording change).
            // m37 r18 step 4: the table of a cached position has no grant (`table_of_bytes`
            // gives the table and its raise; the grants are the position's bytes) and the
            // both-grants test reads the grant bytes (the codec is in the conversion key: no
            // recording change).
            // m38: `conv_key` hashes the codec's FORMAT_VERSION and the self-check maps the
            // codec's typed error (the conversion key changes; the engine's side does not).
            // F17.1: `ReportSide` for `Recorder` and `Replay` (read accessors of the reports a
            // recording already holds; no recording change).
            (&b"FFBDIFF4"[..], "5609eb71a54a8931"),
            "cache.rs changed: bump MAGIC if a recording's content can change, then update the pair"
        );
        // (F17.1 close-out) `build.rs` and `key_norm.rs` decide what is keyed; they are in the
        // slow key by `KEY_VERSION`, their token form guarded here.
        assert_eq!(
            (env!("FFB_CACHE_KEY_VERSION"), env!("FFB_CACHE_GUARD_BUILD")),
            ("1", "53898f2e977604b0"),
            "build.rs or key_norm.rs changed: bump KEY_VERSION if a recording of other sources could pass as this build's, then update the pair"
        );
    }

    mod key_norm {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/key_norm.rs"));
    }

    /// (F17.1 close-out) The conversion key holds what a stored conversion depends on, and no
    /// more: the token form of the closure (a comment, a doc, whitespace or the test module moves
    /// nothing; code does), no report module, no rule or step, no recording hook; `lib.rs` only
    /// with the closure's `mod` lines. The hooks it skips cannot change a position: each takes
    /// the board by shared reference and returns nothing, and `Board` has no interior
    /// mutability.
    #[test]
    fn the_conversion_key_skips_comments_tests_and_the_report_hooks() {
        use key_norm::rust_tokens;
        let code = "pub fn f(a: &Board) -> u8 {\n    let s = \"a  // b\";\n    a.x + 1\n}\n";
        let same = "/// Doc.\npub fn f(a: &Board)  -> u8 { // note\n  /* block /* nested */ */ let s = \"a  // b\";\r\n\n    a.x + 1 }";
        assert_eq!(rust_tokens(code), rust_tokens(same));
        assert_eq!(rust_tokens(code), "pub fn f(a: &Board) -> u8 { let s = \"a  // b\"; a.x + 1 }");
        // Code and the inside of a literal count.
        assert_ne!(rust_tokens(code), rust_tokens(&code.replace("+ 1", "+ 2")));
        assert_ne!(rust_tokens(code), rust_tokens(&code.replace("\"a  // b\"", "\"a // b\"")));
        assert_ne!(rust_tokens("a & &b"), rust_tokens("a &&b"));
        assert_eq!(rust_tokens("let c = '\"'; let d = '/'; x"), "let c = '\"'; let d = '/'; x");
        assert_eq!(rust_tokens("fn g<'a>(x: &'a u8) {} // c"), "fn g<'a>(x: &'a u8) {}");
        assert_eq!(rust_tokens("r#\"a  /* */ b\"# // c"), "r#\"a  /* */ b\"#");
        // A layout macro keeps the text whole.
        assert_eq!(rust_tokens("let l = line!(); // c"), "let l = line!(); // c");

        let conv = env!("FFB_CACHE_KEY_CONV");
        for f in ["crates/ffb-fast/src/report.rs", "crates/ffb-fast/src/chomp_obs.rs", "crates/ffb-fast/src/injury.rs", "crates/ffb-fast/src/dice.rs"] {
            assert!(!conv.split(' ').any(|n| n == f), "{f} in the conversion key: {conv}");
        }
        // The skipped hooks: a shared board, no result, no board with interior mutability.
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../ffb-fast/src/");
        let obs = rust_tokens(&std::fs::read_to_string(format!("{root}chomp_obs.rs")).unwrap());
        // (`\u{7b}` is the opening brace: `build.rs` `without_test_module` counts the braces of
        // this module, literals included.)
        assert!(obs.contains("pub fn observed(board: &Board, chomper: Slot, freed: &[Slot]) \u{7b}"), "{obs}");
        assert!(!obs.contains("&mut") && !obs.contains("unsafe"), "{obs}");
        assert!(obs.contains("pub type Sink = fn(&Board, Slot, &[Slot]);"), "{obs}");
        let board = std::fs::read_to_string(format!("{root}board.rs")).unwrap();
        for cell in ["Cell<", "RefCell", "UnsafeCell", "Atomic"] {
            assert!(!board.contains(cell), "board.rs holds {cell}: the hooks could change it");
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
