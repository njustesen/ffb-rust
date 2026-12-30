//! The legal-action differential (F13, `docs/fast/LEGAL_ACTIONS.md`): at every decision the
//! fast core is in during a differential run (`fast-bench --diff --legal`, live or from the
//! cache), `ffb_fast::legal::legal` lists the legal actions and this probe checks
//!
//! - **completeness**: the action the agent took (mapped to the fast core's command) is in the
//!   list (moves by their last square; the composite declarations, a declaration with its
//!   target, by the declaration alone; skill uses by the answer, whatever skill the agent
//!   named);
//! - **soundness**: every listed code decodes to a command the fast core takes (applied to a
//!   copy: it is not turned away and reaches no unported branch) and that encodes back to the
//!   same code;
//! - **routes** (live runs only, where the existing engine's game is at hand): the fast
//!   core's route table equals the policy's route search on the engine's game
//!   (`legal_routes_ref.rs`), square for square, route length for route length, with
//!   bit-identical probabilities, and every move code decodes to the reference's path;
//! - the list sizes, the time of `legal` and the applies it made, by waiting step.

use crate::legal_routes_ref;
use ffb_engine::step::GameState;
use ffb_fast::dice::SeededDice;
use ffb_fast::geom::Coord;
use ffb_fast::legal::{self, decode, encode, kind_of, sq_of, trial, LegalBuf, Scratch, Status, Trial};
use ffb_fast::machine::Machine;
use ffb_fast::rules::{act, Action, Ctx};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// What applying `a` to a copy changes (the parts of the position, the stack, the dice), for
/// the oracle's samples of codes the direct list misses.
fn trial_changes(m: &Machine<Action>, ctx: &Ctx<SeededDice>, a: Action) -> String {
    use ffb_fast::dice::Dice as _;
    let mut m2 = *m;
    let mut c2 = Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path };
    let mut fx = Box::new(ffb_fast::machine::Fx::new());
    let halt = m2.apply::<ffb_fast::rules::Bb25<SeededDice>>(&mut c2, a, &mut fx);
    let (p, q) = (&ctx.pos, &c2.pos);
    let mut s = format!("halt {halt:?}");
    let mut part = |name: &str, x: String, y: String| {
        if x != y {
            let _ = write!(s, " | {name}: {x} -> {y}");
        }
    };
    part("target", format!("{:?}", p.target), format!("{:?}", q.target));
    part("folded", format!("{:?}", p.folded_blitz_target), format!("{:?}", q.folded_blitz_target));
    part("g", format!("{:?}", p.g), format!("{:?}", q.g));
    part("acting", format!("{:?}", p.acting), format!("{:?}", q.acting));
    part("turn", format!("{:?}", p.turn), format!("{:?}", q.turn));
    part("used", format!("{:?}", p.used), format!("{:?}", q.used));
    part("move_squares", format!("{:?}", p.move_squares), format!("{:?}", q.move_squares));
    part("pass_block", format!("{:?}", p.pass_block), format!("{:?}", q.pass_block));
    part("path", format!("{:?}", ctx.path), format!("{:?}", c2.path));
    part(
        "players",
        format!("{:?} {:?} {}", p.players.grant(), p.players.wisdom(), p.players.identity()),
        format!("{:?} {:?} {}", q.players.grant(), q.players.wisdom(), q.players.identity()),
    );
    part("forwarded",format!("{:?}", m.current()), format!("{:?}", m2.current()));
    part(
        "machine",
        format!("{} {:?} {}", m.is_waiting(), m.forwarded(), m.bad_gotos),
        format!("{} {:?} {}", m2.is_waiting(), m2.forwarded(), m2.bad_gotos),
    );
    for slot in 0..ffb_fast::board::SLOTS {
        if p.players[slot] != q.players[slot] {
            part(&format!("player data {slot}"), format!("{:?} {:?}", p.players[slot].skills(), p.players[slot].stats), format!("{:?} {:?} (differs)", q.players[slot].skills(), q.players[slot].stats));
        }
        part(&format!("arrival {slot}"), format!("{:?}", p.board.arrival(slot as u8)), format!("{:?}", q.board.arrival(slot as u8)));
    }
    for slot in 0..ffb_fast::board::SLOTS as u8 {
        part(
            &format!("slot {slot}"),
            format!("{:?} {:?}", p.board.coord(slot), p.board.state(slot)),
            format!("{:?} {:?}", q.board.coord(slot), q.board.state(slot)),
        );
    }
    part("stack", format!("{:?}", m.stack.entries()), format!("{:?}", m2.stack.entries()));
    part("dice", format!("{}", ctx.dice.main_calls()), format!("{}", c2.dice.main_calls()));
    s
}

static ON: AtomicBool = AtomicBool::new(false);
static ORACLE: AtomicBool = AtomicBool::new(false);
static TIMING: AtomicBool = AtomicBool::new(false);
static DIALOG: AtomicBool = AtomicBool::new(false);

/// The dialog audit (`--legal-dialog`, live games only): at every decision, the listed codes
/// whose kind (or player) the engine's dialog does not offer (`legal_dialog.rs`), and the
/// agents' answers the dialog does not offer. No soundness trials, no oracle, no routes.
pub fn enable_dialog() {
    DIALOG.store(true, Ordering::Relaxed);
}

/// The dialog audit's counts per (fast step, engine dialog, kind): listed codes off the
/// dialog, decisions with such codes, the agent's answers off the dialog, samples.
#[derive(Default)]
struct OffDialog {
    codes: u64,
    decisions: u64,
    agent: u64,
    samples: Vec<String>,
}

static OFF: Mutex<BTreeMap<String, OffDialog>> = Mutex::new(BTreeMap::new());
/// Per (fast step, engine dialog): decisions seen, decisions with an off-dialog code.
static DIALOG_SEEN: Mutex<BTreeMap<String, [u64; 2]>> = Mutex::new(BTreeMap::new());

/// The dialog check of one decision.
fn check_dialog(m: &Machine<Action>, ctx: &Ctx<SeededDice>, buf: &LegalBuf, listed: bool, agent: Option<&Action>, gs: &GameState) {
    let Some(o) = crate::legal_dialog::offer(gs) else { return };
    let step = m.current().map(|e| e.step);
    let base = format!("{step:?} | {}", o.name);
    let mut per_kind: BTreeMap<u8, (u64, Option<Action>)> = BTreeMap::new();
    if listed {
        for &c in buf.as_slice() {
            let a = decode(c, buf);
            if !crate::legal_dialog::offers(&o, &a) {
                let e = per_kind.entry(a.kind).or_insert((0, None));
                e.0 += 1;
                if e.1.is_none() {
                    e.1 = Some(a);
                }
            }
        }
    }
    let agent_off = agent.filter(|a| !crate::legal_dialog::offers(&o, a)).copied();
    {
        let mut seen = DIALOG_SEEN.lock().unwrap();
        let s = seen.entry(base.clone()).or_default();
        s[0] += 1;
        s[1] += (!per_kind.is_empty()) as u64;
    }
    let mut all = OFF.lock().unwrap();
    for (kind, (n, first)) in per_kind {
        let d = all.entry(format!("{base} | listed kind {kind}")).or_default();
        d.codes += n;
        d.decisions += 1;
        if d.samples.len() < 2 {
            if let Some(a) = first {
                d.samples.push(format!("{} CHANGES {}", describe(&a), trial_changes(m, ctx, a)));
            }
        }
    }
    if let Some(a) = agent_off {
        let d = all.entry(format!("{base} | agent kind {}", a.kind)).or_default();
        d.agent += 1;
        if d.samples.len() < 3 {
            d.samples.push(format!("agent {} in list {}", describe(&a), listed && contains(buf, &a, &ctx.pos)));
        }
    }
}

/// The dialog audit's report lines (`DIALOG ...`).
fn dialog_report(out: &mut String) {
    let seen = DIALOG_SEEN.lock().unwrap();
    for (k, [n, off]) in seen.iter() {
        writeln!(out, "DIALOG_SEEN {k}: decisions {n} with_off_dialog_codes {off}").unwrap();
    }
    let all = OFF.lock().unwrap();
    for (k, d) in all.iter() {
        writeln!(out, "DIALOG_OFF {k}: codes {} decisions {} agent {}", d.codes, d.decisions, d.agent).unwrap();
        for s in &d.samples {
            writeln!(out, "DIALOG_SAMPLE {k}: {s}").unwrap();
        }
    }
}

/// (m37 r17) `--legal-early`: the direct lists' trials stop at their first die
/// (`legal::enable_early_side_check`), each stopped trial is run to its end too, and the
/// differences are counted (the EARLY lines of `legal.txt`); the oracle's lists run whole.
static EARLY: AtomicBool = AtomicBool::new(false);
/// By decision step key: [stops, wrong refused, wrong unported]; by command kind: wrong.
static EARLY_STATS: Mutex<(BTreeMap<String, [u64; 3]>, BTreeMap<u8, u64>)> = Mutex::new((BTreeMap::new(), BTreeMap::new()));

/// Turns the early-stop side check on (before the run starts).
pub fn enable_early() {
    EARLY.store(true, Ordering::Relaxed);
    ffb_fast::legal::enable_early_side_check();
}

/// Turns the probe on for this process (before the run starts).
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

/// Also makes every list by trial (`Scratch::oracle`) and compares it with the direct list.
pub fn enable_oracle() {
    ORACLE.store(true, Ordering::Relaxed);
}

/// (12-29) `fast-bench --diff --cert`: a certification run (see [`coverage`]).
static CERT: AtomicBool = AtomicBool::new(false);

pub fn enable_cert() {
    CERT.store(true, Ordering::Relaxed);
}

pub fn cert() -> bool {
    CERT.load(Ordering::Relaxed)
}

/// Times the lists only: no soundness trials, no oracle (a quiet measurement).
pub fn enable_timing() {
    TIMING.store(true, Ordering::Relaxed);
}

#[inline]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// What the probe saw at the decisions of one waiting step.
#[derive(Default, Clone)]
pub struct StepStats {
    pub decisions: u64,
    pub listed: u64,
    pub unsupported: u64,
    pub overflow: u64,
    /// (12-29) Of `listed`: lists cut at CAP (`LegalBuf::truncated`, only Mvp).
    pub truncated: u64,
    /// The agent's action has no fast-core command (the runner drops out there).
    pub agent_unmapped: u64,
    /// The agent's command reaches an unported branch of the fast core, or the fast core
    /// turns it away: not a question of the list.
    pub agent_unported: u64,
    pub agent_refused: u64,
    pub agent_in: u64,
    pub agent_miss: u64,
    /// Agent commands outside the list that the Java client never sends there
    /// (`legal::client_never_sends`): the agent's off-dialog answers, not list gaps (not in
    /// `agent_miss`).
    pub agent_off_dialog: u64,
    /// Of `agent_in`: composite declarations found by their declaration.
    pub composite: u64,
    pub codes: u64,
    pub max_n: u64,
    pub trials: u64,
    pub ns: u128,
    pub max_ns: u128,
    pub sound_ok: u64,
    pub sound_refused: u64,
    pub sound_unported: u64,
    pub sound_bad_code: u64,
    pub route_checks: u64,
    pub route_equal: u64,
    /// Lists whose search left first steps out (not compared with the policy search).
    pub route_masked: u64,
    pub max_cells: u64,
    pub max_layers: u64,
    /// Direct lists compared with the trial oracle, and those equal.
    pub oracle_checks: u64,
    pub oracle_equal: u64,
    /// Codes the oracle lists and the direct list does not.
    pub oracle_missing: u64,
    /// Codes the direct list holds and the oracle does not, by what a trial of them does.
    pub oracle_extra_refused: u64,
    pub oracle_extra_unported: u64,
    pub oracle_extra_accepted: u64,
    pub samples: Vec<String>,
    pub route_samples: Vec<String>,
    pub oracle_samples: Vec<String>,
    /// Oracle differences by (what, kind, low byte of the argument).
    pub oracle_hist: BTreeMap<String, u64>,
    /// The declaration census (oracle mode): key → [not listed, listed] by the trial list.
    pub decl: BTreeMap<String, [u64; 2]>,
    /// Timing mode, the same decision's yardsticks: a plain copy of the machine and the
    /// context (ns, summed), one trial of the first listed code (copy + apply + compare), the
    /// route search of the acting player (every first step, through the ball).
    pub copy_ns: u128,
    pub trial1_ns: u128,
    pub trial1_n: u64,
    pub route_ns: u128,
    pub route_n: u64,
}

static STATS: Mutex<BTreeMap<String, StepStats>> = Mutex::new(BTreeMap::new());
/// (12-29) The unlisted decisions by step, status and team sizes (`coverage`).
static UNLISTED: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
/// (m37 r10) The agent's accepts that name their source (`reroll::named`), by step and name:
/// which sets reach a Drive Bonus re-roll where (the NAMED lines of `legal.txt`).
static NAMED: Mutex<BTreeMap<(String, u16), u64>> = Mutex::new(BTreeMap::new());

/// (12-30) The agent's commands by action kind (`act`): which set plays which kind (the
/// AGENT-KIND lines of `legal.txt`, for the self-play reach in COVERAGE_STATUS).
static AGENT_KINDS: Mutex<[u64; 256]> = Mutex::new([0; 256]);

/// The name of a `reroll::named` value for the NAMED lines.
fn named_text(n: u16) -> String {
    use ffb_fast::reroll::named;
    if n & named::COMPOSED != 0 {
        let mut s = String::new();
        if n & named::PRO != 0 {
            s.push_str("Pro ");
        }
        if n & named::MASCOT != 0 {
            s.push_str("Mascot ");
        }
        if n & named::PART_TEAM != 0 {
            s.push_str("TRR ");
        }
        if n & named::PART_DRIVE_BONUS != 0 {
            s.push_str("DriveBonus ");
        }
        s.trim_end().to_string()
    } else if n & named::SKILL != 0 {
        format!("skill {}", n & 0xff)
    } else {
        format!("{n:#x}")
    }
}

thread_local! {
    static BUF: RefCell<Option<Box<(LegalBuf, Scratch, LegalBuf)>>> = const { RefCell::new(None) };
    /// (m37 r10) The game's seed and the decision's index (set by the runner before each
    /// observation), for the AGENT_MISS lines on stderr.
    static WHERE: std::cell::Cell<(u64, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// (m37 r10) The seed and decision index the next observation belongs to.
pub fn set_where(seed: u64, decision: usize) {
    WHERE.with(|w| w.set((seed, decision)));
}

/// (m37 r10) Every agent miss, one line on stderr with its seed and decision (the samples keep
/// a few a step).
fn report_miss(key: &str, text: &str) {
    let (seed, d) = WHERE.with(|w| w.get());
    eprintln!("AGENT_MISS seed {seed} decision {d} {key}: {text}");
}

const SAMPLES: usize = 12;

/// Keeps a sample: at most [`SAMPLES`] a step, and a third of them a kind of sample (its first
/// word).
fn sample(s: &mut StepStats, text: String) {
    let head = text.split(' ').next().unwrap_or("").to_string();
    let same = s.samples.iter().filter(|x| x.split(' ').next() == Some(head.as_str())).count();
    if s.samples.len() < SAMPLES && same < SAMPLES / 3 {
        s.samples.push(text);
    }
}

/// The agent's command as the list holds it: a composite declaration by its declaration.
fn normalized(a: &Action) -> (Action, bool) {
    match a.kind {
        act::ACTIVATE_WITH_TARGET => {
            let low = a.b & 0xff;
            let declared = if a.b & act::FIRED != 0 {
                if low == ffb_fast::enums::PlayerAction::Pass as i16 {
                    ffb_fast::enums::PlayerAction::PassMove as i16
                } else {
                    ffb_fast::enums::PlayerAction::HandOverMove as i16
                }
            } else {
                low
            };
            (Action::new(act::ACTIVATE, a.a, declared), true)
        }
        act::ACTIVATE_BLOCK if a.b != ffb_fast::steps::NO_PLAYER => {
            (Action::new(act::ACTIVATE_BLOCK, a.a, ffb_fast::steps::NO_PLAYER), true)
        }
        act::ACTIVATE_SKILL_MOVE if a.b & 0xff == act::SKILL_MOVE_SHOT_TO_NOTHING_FIRED => {
            (Action::new(act::ACTIVATE_SKILL_MOVE, a.a, act::SKILL_MOVE_SHOT_TO_NOTHING), true)
        }
        _ => (*a, false),
    }
}

/// Whether the list holds the agent's action. A move by its last square, or by the last square
/// of the path the engine plays (`trim_unsafe_move_stack` cuts a path at the first later square
/// that needs a roll: the rest is never moved).
fn contains(buf: &LegalBuf, a: &Action, pos: &ffb_fast::state::Position) -> bool {
    let codes = buf.as_slice();
    match a.kind {
        act::MOVE | act::BLITZ_MOVE => {
            let has = |last: Option<&Coord>| {
                let Some(last) = last else { return false };
                if !last.is_on_pitch() {
                    return false;
                }
                let sq = last.index() as u32;
                codes.iter().any(|&c| kind_of(c) == a.kind && sq_of(c) == sq)
            };
            if has(a.path.as_slice().last()) {
                return true;
            }
            let slot = pos.acting.slot;
            if slot == ffb_fast::board::NO_SLOT {
                return false;
            }
            let from = pos.board.coord(slot);
            let jumping = pos.acting.flag(ffb_fast::state::ap::JUMPING);
            match ffb_fast::moves::trim_unsafe_move_stack(pos, from, &a.path, jumping) {
                Ok(t) => has(t.as_slice().last()),
                Err(_) => false,
            }
        }
        act::USE_SKILL => codes.iter().any(|&c| {
            let d = decode(c, buf);
            d.kind == act::USE_SKILL && (d.a != 0) == (a.a != 0)
        }),
        _ => ffb_fast::legal::encode_in(a, buf).is_some_and(|c| codes.contains(&c)),
    }
}

pub(crate) fn describe(a: &Action) -> String {
    match a.kind {
        act::MOVE | act::BLITZ_MOVE => format!("kind {} path {:?}", a.kind, a.path.as_slice().iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()),
        _ if !a.path.is_empty() => {
            format!("kind {} a {} b {} path {:?}", a.kind, a.a, a.b, a.path.as_slice().iter().map(|c| (c.x, c.y)).collect::<Vec<_>>())
        }
        _ => format!("kind {} a {} b {}", a.kind, a.a, a.b),
    }
}

/// What the list knows about a missed agent action (the acting player, the route table).
fn why(ctx: &Ctx<SeededDice>, buf: &LegalBuf, a: &Action) -> String {
    let pos = &ctx.pos;
    let slot = pos.acting.slot;
    let mut s = String::new();
    if slot != ffb_fast::board::NO_SLOT {
        let p = &pos.players[slot as usize];
        let skills: Vec<_> = ffb_fast::enums::SkillId::ALL.iter().filter(|&&k| p.has_skill(k)).collect();
        let _ = write!(
            s,
            "acting {slot} action {:?} at {:?} ma {} move {} flags {:#x} skills {skills:?} ball {:?} in_play {} moving {} turn_mode {:?}",
            pos.acting.action,
            pos.board.coord(slot),
            pos.ma(slot),
            pos.acting.current_move,
            pos.acting.flags,
            pos.g.ball,
            pos.g.ball_in_play,
            pos.g.ball_moving,
            pos.g.turn_mode,
        );
    }
    if a.kind == act::HAND_OFF && (0..ffb_fast::board::SLOTS as i16).contains(&a.a) {
        let p = a.a as u8;
        let _ = write!(s, "; receiver {p} state {:?} at {:?}", pos.board.state(p), pos.board.coord(p));
    }
    if matches!(a.kind, act::ACTIVATE | act::ACTIVATE_WITH_TARGET | act::ACTIVATE_BLOCK | act::ACTIVATE_SKILL_MOVE)
        && (0..ffb_fast::board::SLOTS as i16).contains(&a.a)
    {
        let p = a.a as u8;
        let _ = write!(
            s,
            "; player {p} state {:?} at {:?} ball {:?} target {:?} turn_mode {:?} last {:?} timeout {} bomb {} {:?} stalling {} turn {:?}",
            pos.board.state(p),
            pos.board.coord(p),
            pos.g.ball,
            pos.target.is_some(),
            pos.g.turn_mode,
            pos.g.last_turn_mode,
            pos.g.timeout_enforced,
            pos.g.original_bombardier,
            pos.g.throw_two_bombs,
            pos.g.stalling,
            pos.turn[!pos.g.home_playing as usize].turn_nr,
        );
        let skills: Vec<_> = ffb_fast::enums::SkillId::ALL.iter().filter(|&&k| pos.players[p as usize].has_skill(k)).collect();
        let _ = write!(s, " skills {skills:?}");
        if a.kind == act::ACTIVATE {
            let _ = write!(s, " acting {:?} turn data {:?}", pos.acting, pos.turn[!pos.g.home_playing as usize]);
        }
    }
    if a.kind == act::PLACE_PLAYER && (0..ffb_fast::board::SLOTS as i16).contains(&a.a) {
        let p = a.a as u8;
        let kinds: Vec<u8> = buf.as_slice().iter().map(|&c| kind_of(c)).collect();
        let _ = write!(
            s,
            "; player {p} state {:?} at {:?} turn_mode {:?} last {:?} home_playing {} ball {:?} listed kinds {kinds:?}",
            pos.board.state(p),
            pos.board.coord(p),
            pos.g.turn_mode,
            pos.g.last_turn_mode,
            pos.g.home_playing,
            pos.g.ball,
        );
    }
    if matches!(a.kind, act::MOVE | act::BLITZ_MOVE) {
        let _ = write!(s, "; table start {:?} layers {} masked {} cells {}", buf.routes.start(), buf.routes.layers, buf.routes.masked, buf.routes.len());
        for (k, c) in a.path.as_slice().iter().enumerate() {
            let sq = c.index();
            let mut have = Vec::new();
            let mut at = buf.routes.first(sq);
            while let Some(i) = at {
                let (steps, next) = buf.routes.cell(i);
                have.push(steps);
                at = next;
            }
            let _ = write!(s, " [{} {:?} at {:?} occ {}]", k + 1, (c.x, c.y), have, pos.board.player_at(*c));
        }
    }
    s
}

/// One decision: `m` waits, the agent answers `agent` (mapped; `None`: no command), `g` is
/// the existing engine's game at the same decision when the run is live.
pub fn observe(m: &Machine<Action>, ctx: &Ctx<SeededDice>, agent: Option<&Action>, g: Option<&GameState>) {
    let Some(e) = m.current() else { return };
    if let Some(gs) = g {
        check_decider(m, ctx, gs);
    }
    let mut key = format!("{:?}", e.step);
    if e.step == ffb_fast::enums::StepId::InitSelecting {
        key.push_str(if ctx.pos.acting.slot == ffb_fast::board::NO_SLOT { " (select)" } else { " (declared)" });
    }
    // Timing mode: the turns outside a regular or blitz turn apart (their moves are tried).
    if TIMING.load(Ordering::Relaxed)
        && matches!(e.step, ffb_fast::enums::StepId::InitSelecting | ffb_fast::enums::StepId::InitMoving)
        && !matches!(ctx.pos.g.turn_mode, ffb_fast::enums::TurnMode::Regular | ffb_fast::enums::TurnMode::Blitz)
    {
        key.push_str(&format!(" [{:?}]", ctx.pos.g.turn_mode));
    }
    // Timing mode: a jumping player apart (his jump routes are tried).
    if TIMING.load(Ordering::Relaxed)
        && matches!(e.step, ffb_fast::enums::StepId::InitSelecting | ffb_fast::enums::StepId::InitMoving)
        && ctx.pos.acting.slot != ffb_fast::board::NO_SLOT
        && ctx.pos.acting.flag(ffb_fast::state::ap::JUMPING)
    {
        key.push_str(" (jumping)");
    }
    if let Some(a) = agent {
        AGENT_KINDS.lock().unwrap()[a.kind as usize] += 1;
        if a.kind == act::USE_RE_ROLL && a.a != 0 {
            *NAMED.lock().unwrap().entry((key.clone(), a.a as u16)).or_default() += 1;
        }
    }
    BUF.with(|cell| {
        let mut cell = cell.borrow_mut();
        let bs = cell.get_or_insert_with(|| Box::new((LegalBuf::new(), Scratch::new(), LegalBuf::new())));
        let (buf, scratch, obuf) = (&mut bs.0, &mut bs.1, &mut bs.2);
        let early = EARLY.load(Ordering::Relaxed);
        if early {
            scratch.early = true;
            scratch.early_stops = 0;
            scratch.early_wrong = [[0; 2]; 256];
            scratch.early_wrong_kind = [0; 64];
        }
        let t0 = Instant::now();
        let status = legal::legal(m, ctx, buf, scratch);
        let ns = t0.elapsed().as_nanos();
        if early {
            // Only the direct list's trials; the oracle and the soundness trials run whole.
            scratch.early = false;
            let (wr, wu) = scratch.early_wrong.iter().fold((0u64, 0u64), |a, w| (a.0 + w[0] as u64, a.1 + w[1] as u64));
            let mut es = EARLY_STATS.lock().unwrap();
            let v = es.0.entry(key.clone()).or_default();
            v[0] += scratch.early_stops;
            v[1] += wr;
            v[2] += wu;
            for (k, n) in scratch.early_wrong_kind.iter().enumerate() {
                if *n > 0 {
                    *es.1.entry(k as u8).or_default() += *n as u64;
                }
            }
        }
        let mut st = StepStats::default();
        st.decisions = 1;
        st.ns = ns;
        st.max_ns = ns;
        st.trials = buf.trials as u64;
        match status {
            Status::Listed => st.listed = 1,
            Status::Unsupported(_) => st.unsupported = 1,
            Status::Overflow => st.overflow = 1,
            Status::NoDecision => return,
        }
        st.truncated = (status == Status::Listed && buf.truncated()) as u64;
        // (12-29) What an unlisted decision held, for the coverage table: the team's players
        // and the eligible ones (an MVP nomination, a kick-off set).
        if status != Status::Listed {
            let pos = &ctx.pos;
            let el = |t: usize| (0..(pos.g.team_players[t] as usize).min(ffb_fast::board::TEAM_SLOTS)).filter(|&i| pos.g.mvp_ineligible[t] & (1 << i) == 0).count();
            *UNLISTED.lock().unwrap().entry(format!("{key} {status:?} players {}/{} mvp-eligible {}/{} nominations {}", pos.g.team_players[0], pos.g.team_players[1], el(0), el(1), pos.g.mvp_nominations)).or_default() += 1;
        }
        let timing = TIMING.load(Ordering::Relaxed);
        // The dialog audit: the off-dialog codes and answers, and completeness; nothing else.
        if DIALOG.load(Ordering::Relaxed) {
            if let Some(gs) = g {
                check_dialog(m, ctx, buf, status == Status::Listed, agent, gs);
            }
            if status == Status::Listed {
                st.codes = buf.n as u64;
                st.max_n = buf.n as u64;
            }
            match agent {
                None => st.agent_unmapped = 1,
                Some(a) => match trial(m, ctx, *a, scratch) {
                    Trial::Unported => st.agent_unported = 1,
                    Trial::Refused => st.agent_refused = 1,
                    Trial::Accepted if status == Status::Listed => {
                        let (n, composite) = normalized(a);
                        if contains(buf, a, &ctx.pos) {
                            st.agent_in = 1;
                        } else if contains(buf, &n, &ctx.pos) {
                            st.agent_in = 1;
                            st.composite = composite as u64;
                        } else if ffb_fast::legal::client_never_sends(&ctx.pos, a) {
                            st.agent_off_dialog = 1;
                            sample(&mut st, format!("off-dialog agent {} (n {}) {}", describe(a), buf.n, why(ctx, buf, a)));
                        } else if buf.truncated() {
                            // (12-29) A legal set past the cut of a truncated list: not a gap.
                        } else {
                            st.agent_miss = 1;
                            let text = format!("miss {} (n {}) {}", describe(a), buf.n, why(ctx, buf, a));
                            report_miss(&key, &text);
                            sample(&mut st, text);
                        }
                    }
                    Trial::Accepted => {}
                },
            }
            let mut all = STATS.lock().unwrap();
            merge(all.entry(key).or_default(), st);
            return;
        }
        if timing {
            if status == Status::Listed {
                st.codes = buf.n as u64;
                st.max_n = buf.n as u64;
            }
            // The yardsticks of this decision (same machine load as the list).
            const COPIES: u32 = 4;
            let t1 = Instant::now();
            for _ in 0..COPIES {
                let m2 = std::hint::black_box(*m);
                let c2 = std::hint::black_box(Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path });
                std::hint::black_box((&m2, &c2));
            }
            st.copy_ns = t1.elapsed().as_nanos() / COPIES as u128;
            if status == Status::Listed && buf.n > 0 {
                let a = decode(buf.codes[0], buf);
                let t2 = Instant::now();
                std::hint::black_box(trial(m, ctx, a, scratch));
                st.trial1_ns = t2.elapsed().as_nanos();
                st.trial1_n = 1;
            }
            let acting = ctx.pos.acting.slot;
            if acting != ffb_fast::board::NO_SLOT && ctx.pos.board.state(acting).is_some() && ctx.pos.board.coord(acting).is_on_pitch() {
                let r = &mut obuf.routes;
                r.through_ball = true;
                let t3 = Instant::now();
                r.search(&ctx.pos);
                st.route_ns = t3.elapsed().as_nanos();
                st.route_n = 1;
            }
            let mut all = STATS.lock().unwrap();
            merge(all.entry(key).or_default(), st);
            return;
        }
        // The trial oracle: the same list made by trial.
        if status == Status::Listed && ORACLE.load(Ordering::Relaxed) {
            scratch.oracle = true;
            let ostatus = legal::legal(m, ctx, obuf, scratch);
            scratch.oracle = false;
            st.oracle_checks = 1;
            // (12-29) Compared by `list_key`: an indexed player set's code depends on its list.
            let keyed = |b: &LegalBuf| {
                let mut v: Vec<(u64, u32)> = b.as_slice().iter().map(|&c| (legal::list_key(c, b), c)).collect();
                v.sort_unstable();
                v.dedup_by_key(|x| x.0);
                v
            };
            let (dk, ok) = (keyed(buf), keyed(obuf));
            let d: Vec<u64> = dk.iter().map(|x| x.0).collect();
            let o: Vec<u64> = ok.iter().map(|x| x.0).collect();
            if ostatus == Status::Listed && m.current().is_some_and(|e| e.step == ffb_fast::enums::StepId::InitSelecting) {
                let oc: Vec<u32> = ok.iter().map(|x| x.1).collect();
                declaration_census(&mut st, ctx, &oc);
            }
            // (12-30) The commands, not only the code values: a route code is a square and a
            // length read through its list's route table, so two lists can hold the same code
            // for different paths (a table rebuilt after the codes were listed). Every route code
            // both lists hold is decoded through each list's table and the paths compared; a
            // difference counts as a bad code and the lists as unequal.
            let mut decoded_differ = 0u64;
            if ostatus == Status::Listed {
                for &(k, c) in &dk {
                    if !matches!(kind_of(c), act::MOVE | act::BLITZ_MOVE) {
                        continue;
                    }
                    if let Ok(j) = ok.binary_search_by_key(&k, |x| x.0) {
                        let (a, b) = (decode(c, buf), decode(ok[j].1, obuf));
                        if a.path != b.path {
                            decoded_differ += 1;
                            if st.oracle_samples.len() < SAMPLES {
                                st.oracle_samples.push(format!("decoded differently: list {} oracle {}", describe(&a), describe(&b)));
                            }
                        }
                    }
                }
                st.sound_bad_code += decoded_differ;
            }
            if ostatus != Status::Listed {
                st.oracle_samples.push(format!("oracle status {ostatus:?}"));
            } else if d == o && decoded_differ == 0 {
                st.oracle_equal = 1;
            } else if d == o {
                *st.oracle_hist.entry("decoded differently (route codes)".to_string()).or_default() += decoded_differ;
            } else {
                for &(k, c) in &ok {
                    if d.binary_search(&k).is_err() {
                        st.oracle_missing += 1;
                        *st.oracle_hist.entry(format!("missing kind {} arg {}", kind_of(c), c & 0xff)).or_default() += 1;
                        let a = decode(c, obuf);
                        if st.oracle_samples.len() < SAMPLES / 2 {
                            st.oracle_samples.push(format!("missing {} {} CHANGES {}", describe(&a), why(ctx, obuf, &a), trial_changes(m, ctx, a)));
                        }
                    }
                }
                for &(k, c) in &dk {
                    if o.binary_search(&k).is_err() {
                        let a = decode(c, buf);
                        let t = trial(m, ctx, a, scratch);
                        match t {
                            Trial::Refused => st.oracle_extra_refused += 1,
                            Trial::Unported => st.oracle_extra_unported += 1,
                            Trial::Accepted => st.oracle_extra_accepted += 1,
                        }
                        *st.oracle_hist.entry(format!("extra {t:?} kind {} arg {}", kind_of(c), c & 0xff)).or_default() += 1;
                        if st.oracle_samples.len() < SAMPLES {
                            st.oracle_samples.push(format!("extra {t:?} {} {}", describe(&a), why(ctx, buf, &a)));
                        }
                    }
                }
            }
        }
        if status == Status::Listed {
            st.codes = buf.n as u64;
            st.max_n = buf.n as u64;
            // Soundness.
            for i in 0..buf.n {
                let c = buf.codes[i];
                let a = decode(c, buf);
                let route = matches!(a.kind, act::MOVE | act::BLITZ_MOVE);
                if route && a.path.is_empty() || !route && legal::encode_in(&a, buf) != Some(c) {
                    st.sound_bad_code += 1;
                    sample(&mut st, format!("bad code {c:#x} -> {}", describe(&a)));
                    continue;
                }
                match trial(m, ctx, a, scratch) {
                    Trial::Accepted => st.sound_ok += 1,
                    Trial::Refused => {
                        st.sound_refused += 1;
                        sample(&mut st, format!("refused listed {} {}", describe(&a), why(ctx, buf, &a)));
                    }
                    Trial::Unported => {
                        st.sound_unported += 1;
                        sample(&mut st, format!("unported listed {} CHANGES {}", describe(&a), trial_changes(m, ctx, a)));
                    }
                }
            }
            st.max_cells = buf.routes.len() as u64;
            st.max_layers = buf.routes.layers as u64;
        }
        // Completeness.
        match agent {
            None => st.agent_unmapped = 1,
            Some(a) => match trial(m, ctx, *a, scratch) {
                Trial::Unported => st.agent_unported = 1,
                Trial::Refused => {
                    st.agent_refused = 1;
                }
                Trial::Accepted if status == Status::Listed => {
                    let (n, composite) = normalized(a);
                    if contains(buf, a, &ctx.pos) {
                        st.agent_in = 1;
                    } else if contains(buf, &n, &ctx.pos) {
                        st.agent_in = 1;
                        st.composite = composite as u64;
                    } else if ffb_fast::legal::client_never_sends(&ctx.pos, a) {
                        st.agent_off_dialog = 1;
                        sample(&mut st, format!("off-dialog agent {} (n {}) {}", describe(a), buf.n, why(ctx, buf, a)));
                    } else if buf.truncated() {
                        // (12-29) A legal set past the cut of a truncated list: not a gap.
                    } else {
                        st.agent_miss = 1;
                        let text = format!("miss {} (n {}) {}", describe(a), buf.n, why(ctx, buf, a));
                        report_miss(&key, &text);
                        sample(&mut st, text);
                    }
                }
                Trial::Accepted => {}
            },
        }
        // Routes against the reference search on the engine's game: the fast search in the
        // policy's form (every first step, the loose ball ends a route) on every list with
        // moves; `route_masked` counts the lists whose own table differs from that form (first
        // steps left out, or a loose ball on the pitch).
        if let Some(g) = g {
            let moves = buf.as_slice().iter().any(|&c| matches!(kind_of(c), act::MOVE | act::BLITZ_MOVE));
            if status == Status::Listed && moves {
                let loose = ctx.pos.g.ball_in_play && ctx.pos.g.ball_moving && ctx.pos.g.ball.is_on_pitch();
                st.route_masked = (buf.routes.masked || loose) as u64;
                let policy = &mut obuf.routes;
                policy.through_ball = false;
                policy.search(&ctx.pos);
                st.route_checks = 1;
                let own = (st.route_masked == 0).then_some(&*buf);
                match route_diff(g, policy, own) {
                    None => st.route_equal = 1,
                    Some(d) => st.route_samples.push(d),
                }
            }
        }
        let mut all = STATS.lock().unwrap();
        merge(all.entry(key).or_default(), st);
    });
}

/// The skill a declaration belongs to, for the census.
fn declaration_skill(a: ffb_fast::enums::PlayerAction) -> Option<ffb_fast::enums::SkillId> {
    use ffb_fast::enums::{PlayerAction as P, SkillId as S};
    Some(match a {
        P::ThrowBomb => S::Bombardier,
        P::ThrowKeg => S::BeerBarrelBash,
        P::RaidingParty => S::RaidingParty,
        P::BalefulHex => S::BalefulHex,
        P::ThenIStartedBlastin => S::ThenIStartedBlastin,
        P::WisdomOfTheWhiteDwarf => S::WisdomOfTheWhiteDwarf,
        P::AutoGazeZoat => S::ExcuseMeAreYouAZoat,
        P::Stab => S::Stab,
        P::Chainsaw => S::Chainsaw,
        P::BreatheFire => S::BreatheFire,
        P::ProjectileVomit => S::ProjectileVomit,
        P::Gaze => S::HypnoticGaze,
        P::ThrowTeamMate => S::ThrowTeamMate,
        P::KickTeamMate => S::KickTeamMate,
        P::Punt => S::Punt,
        P::Treacherous => S::Treacherous,
        _ => return None,
    })
}

/// In oracle mode at StepInitSelecting: for every selectable player and every declaration the
/// turn allows, whether the trial list holds the bare declaration (and the block without a
/// defender), by the facts a direct rule can read (`DECL` lines of the report).
fn declaration_census(st: &mut StepStats, ctx: &Ctx<SeededDice>, oracle: &[u32]) {
    use ffb_fast::enums::PlayerAction as P;
    let pos = &ctx.pos;
    let declared = pos.acting.slot != ffb_fast::board::NO_SLOT;
    const ALL: &[P] = &[
        P::Move,
        P::Blitz,
        P::Pass,
        P::HailMaryPass,
        P::HandOver,
        P::PassMove,
        P::HandOverMove,
        P::ThrowTeamMate,
        P::KickTeamMate,
        P::ThrowBomb,
        P::Gaze,
        P::Punt,
        P::SecureTheBall,
        P::ThrowKeg,
        P::WisdomOfTheWhiteDwarf,
        P::RaidingParty,
        P::AutoGazeZoat,
        P::BalefulHex,
        P::ThenIStartedBlastin,
        P::Treacherous,
        P::Stab,
        P::BreatheFire,
        P::Chainsaw,
        P::Chomp,
        P::ProjectileVomit,
        P::Block,
    ];
    for slot in 0..ffb_fast::board::SLOTS as u8 {
        let Some(state) = pos.board.state(slot) else { continue };
        if !pos.is_active_team(slot) || !pos.board.coord(slot).is_on_pitch() || !state.is_active() {
            continue;
        }
        let standing = state.is_standing();
        let carrier = pos.g.ball == pos.board.coord(slot);
        for &a in ALL {
            if !ffb_fast::limits::allows(pos, slot, Some(a)) {
                continue;
            }
            let code = if a == P::Block {
                encode(&Action::new(act::ACTIVATE_BLOCK, slot as i16, ffb_fast::steps::NO_PLAYER))
            } else {
                encode(&Action::new(act::ACTIVATE, slot as i16, a as i16))
            };
            let Some(code) = code else { continue };
            let listed = oracle.binary_search(&code).is_ok();
            let skill = declaration_skill(a).map(|s| pos.players[slot as usize].has_skill(s));
            let me = pos.acting.slot == slot;
            if declared && !me {
                continue;
            }
            let ts = pos.turn[!pos.g.home_playing as usize].flag(ffb_fast::state::td::TURN_STARTED);
            let free = pos.board.coord(slot).neighbours().iter().any(|n| n.is_on_pitch() && pos.board.player_at(*n) == ffb_fast::board::NO_SLOT);
            let key = format!(
                "{} {a:?} standing {standing} carrier {carrier} skill {skill:?} self {me} acting {:?} ts {ts} stall {} free {free} ma {}",
                if declared { "declared" } else { "select" },
                pos.acting.action.filter(|_| declared),
                pos.g.stalling,
                pos.ma(slot).min(1),
            );
            let e = st.decl.entry(key).or_default();
            e[listed as usize] += 1;
        }
    }
}

/// The first difference between the fast route table `routes` and the reference search on
/// the engine's game, `None` when they agree.
fn route_diff(g: &GameState, routes: &ffb_fast::legal::routes::Routes, listed: Option<&LegalBuf>) -> Option<String> {
    let game = &g.game;
    let acting = &game.acting_player;
    let id = acting.player_id.as_deref()?;
    let Some(player) = game.player(id) else { return Some("no acting player in the engine".into()) };
    let r = legal_routes_ref::find_routes(game, acting, player);
    let mut want: Vec<(i8, i8, usize, u64)> = Vec::new();
    for (x, y, k, p) in r.cells() {
        let c = match crate::convert::coord(ffb_model::types::FieldCoordinate::new(x, y)) {
            Ok(c) => c,
            Err(e) => return Some(format!("coord {x},{y}: {e}")),
        };
        want.push((c.x, c.y, k, p.to_bits()));
    }
    // The fast table goes on past the policy's two rushes (Sprint); compare the policy's layers.
    let policy_max = r.layers.len().saturating_sub(1);
    let mut got: Vec<(i8, i8, usize, u64)> = Vec::new();
    for sq in 0..ffb_fast::geom::SQUARES {
        let mut at = routes.first(sq);
        while let Some(i) = at {
            let (k, next) = routes.cell(i);
            let c = Coord::from_index(sq);
            if k <= policy_max {
                got.push((c.x, c.y, k, routes.prob(sq, k).unwrap_or(-1.0).to_bits()));
            }
            at = next;
        }
    }
    if want != got {
        let first = want.iter().zip(got.iter()).position(|(a, b)| a != b).unwrap_or(want.len().min(got.len()));
        let show = |v: &Vec<(i8, i8, usize, u64)>| v.get(first).map(|t| (t.0, t.1, t.2, f64::from_bits(t.3)));
        let skills: Vec<_> = player.all_skill_ids().collect();
        return Some(format!(
            "{} cells want, {} got; first difference at {first}: want {:?} got {:?}; from {:?} move {} ma {} skills {skills:?} weather {:?}",
            want.len(),
            got.len(),
            show(&want),
            show(&got),
            (r.start.x, r.start.y),
            acting.current_move,
            player.movement_with_modifiers(),
            game.field_model.weather,
        ));
    }
    // Every move code decodes to the reference's path (when the list's own table is the
    // policy's).
    let Some(buf) = listed else { return None };
    for &c in buf.as_slice() {
        if !matches!(kind_of(c), act::MOVE | act::BLITZ_MOVE) {
            continue;
        }
        let a = decode(c, buf);
        let target = Coord::from_index(sq_of(c) as usize);
        let steps = (c & 0x1ff) as usize;
        if steps > policy_max {
            continue;
        }
        let reference = r.path(ffb_model::types::FieldCoordinate::new(target.x as i32, target.y as i32), steps);
        let fast: Vec<(i32, i32)> = a.path.as_slice().iter().map(|c| (c.x as i32, c.y as i32)).collect();
        let reference: Option<Vec<(i32, i32)>> = reference.map(|p| p.iter().map(|c| (c.x, c.y)).collect());
        if reference.as_ref() != Some(&fast) {
            return Some(format!("path to {:?} in {steps}: want {reference:?} got {fast:?}", (target.x, target.y)));
        }
    }
    None
}

fn merge(t: &mut StepStats, s: StepStats) {
    t.decisions += s.decisions;
    t.listed += s.listed;
    t.unsupported += s.unsupported;
    t.overflow += s.overflow;
    t.truncated += s.truncated;
    t.agent_unmapped += s.agent_unmapped;
    t.agent_unported += s.agent_unported;
    t.agent_refused += s.agent_refused;
    t.agent_in += s.agent_in;
    t.agent_miss += s.agent_miss;
    t.agent_off_dialog += s.agent_off_dialog;
    t.composite += s.composite;
    t.codes += s.codes;
    t.max_n = t.max_n.max(s.max_n);
    t.trials += s.trials;
    t.ns += s.ns;
    t.max_ns = t.max_ns.max(s.max_ns);
    t.sound_ok += s.sound_ok;
    t.sound_refused += s.sound_refused;
    t.sound_unported += s.sound_unported;
    t.sound_bad_code += s.sound_bad_code;
    t.route_checks += s.route_checks;
    t.route_equal += s.route_equal;
    t.route_masked += s.route_masked;
    t.max_cells = t.max_cells.max(s.max_cells);
    t.max_layers = t.max_layers.max(s.max_layers);
    for x in s.samples {
        sample(t, x);
    }
    for x in s.route_samples {
        if t.route_samples.len() < SAMPLES {
            t.route_samples.push(x);
        }
    }
    // Missing codes (the direct list is incomplete) are kept even when extras filled the
    // samples: up to SAMPLES / 2 of them past the cap.
    for x in s.oracle_samples {
        let missing = x.starts_with("missing");
        let kept_missing = t.oracle_samples.iter().filter(|y| y.starts_with("missing")).count();
        if t.oracle_samples.len() < SAMPLES || (missing && kept_missing < SAMPLES / 2) {
            t.oracle_samples.push(x);
        }
    }
    for (k, v) in s.oracle_hist {
        *t.oracle_hist.entry(k).or_default() += v;
    }
    for (k, v) in s.decl {
        let e = t.decl.entry(k).or_default();
        e[0] += v[0];
        e[1] += v[1];
    }
    t.oracle_checks += s.oracle_checks;
    t.oracle_equal += s.oracle_equal;
    t.oracle_missing += s.oracle_missing;
    t.oracle_extra_refused += s.oracle_extra_refused;
    t.oracle_extra_unported += s.oracle_extra_unported;
    t.oracle_extra_accepted += s.oracle_extra_accepted;
    t.copy_ns += s.copy_ns;
    t.trial1_ns += s.trial1_ns;
    t.trial1_n += s.trial1_n;
    t.route_ns += s.route_ns;
    t.route_n += s.route_n;
}

/// The stats so far, by waiting step.
/// The decider check of one (fast step, engine prompt) pair.
#[derive(Default)]
struct DeciderStats {
    checks: u64,
    miss: u64,
    samples: Vec<String>,
}

static DECIDER: Mutex<BTreeMap<String, DeciderStats>> = Mutex::new(BTreeMap::new());
/// Decisions whose engine prompt goes to both coaches or to none (not checked).
static DECIDER_NONE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The block dice of `prompt()` against the engine's BlockChoice prompt: checks, mismatches,
/// samples.
static BLOCK_DICE: Mutex<(u64, u64, Vec<String>)> = Mutex::new((0, 0, Vec::new()));

/// `decider()` and `prompt()` against the engine's prompt at the same decision.
fn check_decider(m: &Machine<Action>, ctx: &Ctx<SeededDice>, gs: &GameState) {
    use crate::decider_ref;
    let Some(want) = decider_ref::addressee(gs) else {
        DECIDER_NONE.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let got = ffb_fast::legal::prompt::decider(m, &ctx.pos);
    let step = m.current().map(|e| e.step);
    let key = format!("{:?} / {}", step, decider_ref::prompt_kind(gs));
    {
        let mut all = DECIDER.lock().unwrap();
        let d = all.entry(key).or_default();
        d.checks += 1;
        if got != want {
            d.miss += 1;
            if d.samples.len() < 3 {
                let pos = &ctx.pos;
                d.samples.push(format!(
                    "want home={want} got home={got}; home_playing {} turn_mode {:?} acting {} defender {} thrower {} phase {:#x} p {:?}",
                    pos.g.home_playing,
                    pos.g.turn_mode,
                    pos.acting.slot,
                    pos.g.defender,
                    pos.g.thrower,
                    m.current().map_or(0, |e| e.phase),
                    m.current().map(|e| e.p),
                ));
            }
        }
    }
    // The block dice the engine shows with its die choice.
    if let Some((dice, own, nr)) = decider_ref::block_choice(gs) {
        let p = ffb_fast::legal::prompt::prompt(m, ctx);
        let mut b = BLOCK_DICE.lock().unwrap();
        b.0 += 1;
        let faces: Vec<i32> = p.block.map(|bd| bd.faces[..bd.n as usize].iter().map(|&f| f as i32).collect()).unwrap_or_default();
        let chooser_ok = p.block.is_some_and(|bd| bd.chooser_home == (if own { ctx.pos.g.home_playing } else { !ctx.pos.g.home_playing }));
        let n_ok = p.block.is_some_and(|bd| bd.n as i32 == nr.abs());
        if faces.as_slice() != dice || !chooser_ok || !n_ok {
            b.1 += 1;
            if b.2.len() < 10 {
                b.2.push(format!("engine dice {dice:?} own {own} nr {nr}; fast {:?}", p.block));
            }
        }
    }
}

pub fn stats() -> BTreeMap<String, StepStats> {
    STATS.lock().unwrap().clone()
}

/// (12-29) The decisions `legal()` gave no list (unsupported or overflow): the oracle checks
/// none of them, so "the lists are equal" holds for the listed ones only. One line
/// `LEGAL-COVERAGE decisions=D listed=L unsupported=U overflow=O input=I` (I: the purchases at
/// BuyInducements, a game-start input, not counted in U), then one `LEGAL-UNLISTED`
/// line a step with such decisions; `Some(that text)` when there are any, for the FAIL line of
/// a certification run (`fast-bench --diff --cert`).
///
/// `truncated=T` (of L): lists cut at CAP (`LegalBuf::truncated`); a certification run takes
/// them at Mvp only (a `LEGAL-TRUNCATED` line names any other step, and fails the run).
pub fn coverage() -> (String, bool) {
    let all = stats();
    let (mut d, mut l, mut u, mut o, mut input, mut tr) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut bad_cut = false;
    let mut lines = String::new();
    for (k, s) in &all {
        d += s.decisions;
        l += s.listed;
        o += s.overflow;
        tr += s.truncated;
        if s.truncated > 0 && k != "Mvp" {
            bad_cut = true;
            writeln!(lines, "LEGAL-TRUNCATED {k} decisions={} truncated={} (only Mvp may cut)", s.decisions, s.truncated).unwrap();
        }
        // (12-29, main's option 3) The purchase is a game-start input like the roster, not a
        // listed decision: the engine agent's command drives it ("input, not listed").
        if k == "BuyInducements" {
            input += s.unsupported;
            if s.overflow > 0 {
                writeln!(lines, "LEGAL-UNLISTED {k} decisions={} unsupported=0 overflow={}", s.decisions, s.overflow).unwrap();
            }
            continue;
        }
        u += s.unsupported;
        if s.unsupported + s.overflow > 0 {
            writeln!(lines, "LEGAL-UNLISTED {k} decisions={} unsupported={} overflow={}", s.decisions, s.unsupported, s.overflow).unwrap();
        }
    }
    for (k, n) in UNLISTED.lock().unwrap().iter() {
        if !k.starts_with("BuyInducements Unsupported") {
            writeln!(lines, "LEGAL-UNLISTED-AT {n:>7} {k}").unwrap();
        }
    }
    (format!("LEGAL-COVERAGE decisions={d} listed={l} unsupported={u} overflow={o} input={input} truncated={tr}\n{lines}"), u + o > 0 || bad_cut)
}

/// (12-30) What fails a certification run in the lists themselves, beside the unlisted
/// decisions of [`coverage`]: a bad code (a route code without a path, a code that does not
/// encode back, or a route code decoded to another path than the oracle's), a listed code the
/// trial turns away or that reaches an unported branch, and a list unequal to the oracle's.
/// One `LEGAL-FAULT` line per step with any; `None` when there are none.
pub fn cert_faults() -> Option<String> {
    let mut lines = String::new();
    for (k, s) in &stats() {
        let unequal = s.oracle_checks - s.oracle_equal.min(s.oracle_checks);
        if s.sound_bad_code + s.sound_refused + s.sound_unported + unequal > 0 {
            writeln!(
                lines,
                "LEGAL-FAULT {k} bad_code={} sound_refused={} sound_unported={} oracle_unequal={} (missing={} extra_refused={} extra_unported={} extra_accepted={})",
                s.sound_bad_code, s.sound_refused, s.sound_unported, unequal, s.oracle_missing, s.oracle_extra_refused, s.oracle_extra_unported, s.oracle_extra_accepted
            )
            .unwrap();
        }
    }
    (!lines.is_empty()).then_some(lines)
}

/// The report `fast-bench --diff --legal` writes (`legal.txt`).
pub fn report() -> String {
    let all = stats();
    let mut out = String::new();
    let mut total = StepStats::default();
    writeln!(
        out,
        "step\tdecisions\tlisted\tunsupported\toverflow\tagent_in\tagent_miss\tcomplete%\tcomposite\tagent_unmapped\tagent_unported\tagent_refused\tsound_ok\tsound_refused\tsound_unported\tbad_code\tavg_n\tmax_n\tavg_trials\tavg_ns\tmax_ns\troute_checks\troute_equal\troute_masked\tmax_cells\tmax_layers\toracle_checks\toracle_equal\toracle_missing\textra_refused\textra_unported\textra_accepted\tavg_copy_ns\tavg_trial1_ns\tavg_route_ns\troute_n\tsum_ns"
    )
    .unwrap();
    let mut rows: Vec<(&String, &StepStats)> = all.iter().collect();
    rows.sort_by(|a, b| b.1.decisions.cmp(&a.1.decisions));
    for (k, s) in &rows {
        row(&mut out, k, s);
        merge(
            &mut total,
            StepStats {
                samples: Vec::new(),
                route_samples: Vec::new(),
                oracle_samples: Vec::new(),
                oracle_hist: BTreeMap::new(),
                decl: BTreeMap::new(),
                ..(*s).clone()
            },
        );
    }
    row(&mut out, "TOTAL", &total);
    // The agent's off-dialog answers (not in agent_miss), per step.
    // (12-29) The lists cut at CAP (only Mvp past 17 eligible), per step.
    writeln!(out, "TRUNCATED total {}", total.truncated).unwrap();
    for (k, s) in &rows {
        if s.truncated != 0 {
            writeln!(out, "TRUNCATED {k}: {}", s.truncated).unwrap();
        }
    }
    // (12-30) The agent's commands by action kind, and the kinds 1-101 it never sent.
    {
        let kinds = AGENT_KINDS.lock().unwrap();
        for (k, n) in kinds.iter().enumerate().filter(|p| *p.1 > 0) {
            writeln!(out, "AGENT-KIND {k} {n}").unwrap();
        }
        let never: Vec<String> = (1..=101usize).filter(|k| kinds[*k] == 0).map(|k| k.to_string()).collect();
        writeln!(out, "AGENT-KIND-NEVER {}", never.join(" ")).unwrap();
    }
    writeln!(out, "AGENT_OFF_DIALOG total {}", total.agent_off_dialog).unwrap();
    for (k, s) in &rows {
        if s.agent_off_dialog != 0 {
            writeln!(out, "AGENT_OFF_DIALOG {k}: {}", s.agent_off_dialog).unwrap();
        }
    }
    for (k, s) in &rows {
        for x in &s.samples {
            writeln!(out, "SAMPLE {k}: {x}").unwrap();
        }
        for x in &s.route_samples {
            writeln!(out, "ROUTES {k}: {x}").unwrap();
        }
        for x in &s.oracle_samples {
            writeln!(out, "ORACLE {k}: {x}").unwrap();
        }
        let mut hist: Vec<(&String, &u64)> = s.oracle_hist.iter().collect();
        hist.sort_by(|a, b| b.1.cmp(a.1));
        for (what, n) in hist.iter().take(20) {
            writeln!(out, "ORACLE_HIST {k}: {n} {what}").unwrap();
        }
        for (what, [no, yes]) in &s.decl {
            writeln!(out, "DECL {what}: listed {yes} not {no}").unwrap();
        }
    }
    // The decider check (live runs only: the engine's game names the coach its prompt goes to).
    let dec = DECIDER.lock().unwrap();
    let (checks, miss) = dec.values().fold((0u64, 0u64), |(c, m), d| (c + d.checks, m + d.miss));
    writeln!(out, "DECIDER checks {checks} mismatches {miss} unaddressed {}", DECIDER_NONE.load(Ordering::Relaxed)).unwrap();
    let mut drows: Vec<(&String, &DeciderStats)> = dec.iter().collect();
    drows.sort_by(|a, b| b.1.miss.cmp(&a.1.miss).then(b.1.checks.cmp(&a.1.checks)));
    for (k, d) in drows {
        writeln!(out, "DECIDER {k}: checks {} mismatches {}", d.checks, d.miss).unwrap();
        for x in &d.samples {
            writeln!(out, "DECIDER_SAMPLE {k}: {x}").unwrap();
        }
    }
    let blk = BLOCK_DICE.lock().unwrap();
    writeln!(out, "BLOCKDICE checks {} mismatches {}", blk.0, blk.1).unwrap();
    for x in &blk.2 {
        writeln!(out, "BLOCKDICE_SAMPLE {x}").unwrap();
    }
    drop(blk);
    for ((k, n), c) in NAMED.lock().unwrap().iter() {
        writeln!(out, "NAMED {k}: {} {c}", named_text(*n)).unwrap();
    }
    // (m37 r17) `--legal-early`: the direct lists' trials stopped at their first die, and those
    // whose run to the end is not accepted (by the decision's step, by the command's kind).
    if EARLY.load(Ordering::Relaxed) {
        let e = EARLY_STATS.lock().unwrap();
        let (stops, wr, wu) = e.0.values().fold((0, 0, 0), |a, v| (a.0 + v[0], a.1 + v[1], a.2 + v[2]));
        writeln!(out, "EARLY stops {stops} wrong {} (refused {wr} unported {wu})", wr + wu).unwrap();
        for (k, v) in e.0.iter() {
            writeln!(out, "EARLY {k}: stops {} wrong_refused {} wrong_unported {}", v[0], v[1], v[2]).unwrap();
        }
        for (k, n) in e.1.iter() {
            writeln!(out, "EARLY_KIND {k}: wrong {n}").unwrap();
        }
    }
    dialog_report(&mut out);
    writeln!(
        out,
        "SIZES machine {} position {} ctx {}",
        std::mem::size_of::<Machine<Action>>(),
        std::mem::size_of::<ffb_fast::state::Position>(),
        std::mem::size_of::<Ctx<SeededDice>>()
    )
    .unwrap();
    out
}

fn row(out: &mut String, k: &str, s: &StepStats) {
    let checked = s.agent_in + s.agent_miss;
    let pct = if checked == 0 { 100.0 } else { 100.0 * s.agent_in as f64 / checked as f64 };
    let per = |x: f64, n: u64| if n == 0 { 0.0 } else { x / n as f64 };
    writeln!(
        out,
        "{k}\t{}\t{}\t{}\t{}\t{}\t{}\t{pct:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{:.1}\t{:.0}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.0}\t{:.0}\t{:.0}\t{}\t{}",
        s.decisions,
        s.listed,
        s.unsupported,
        s.overflow,
        s.agent_in,
        s.agent_miss,
        s.composite,
        s.agent_unmapped,
        s.agent_unported,
        s.agent_refused,
        s.sound_ok,
        s.sound_refused,
        s.sound_unported,
        s.sound_bad_code,
        per(s.codes as f64, s.listed),
        s.max_n,
        per(s.trials as f64, s.decisions),
        per(s.ns as f64, s.decisions),
        s.max_ns,
        s.route_checks,
        s.route_equal,
        s.route_masked,
        s.max_cells,
        s.max_layers,
        s.oracle_checks,
        s.oracle_equal,
        s.oracle_missing,
        s.oracle_extra_refused,
        s.oracle_extra_unported,
        s.oracle_extra_accepted,
        per(s.copy_ns as f64, s.decisions),
        per(s.trial1_ns as f64, s.trial1_n),
        per(s.route_ns as f64, s.route_n),
        s.route_n,
        s.ns,
    )
    .unwrap();
}
