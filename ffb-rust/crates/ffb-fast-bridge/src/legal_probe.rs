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

static ON: AtomicBool = AtomicBool::new(false);

/// Turns the probe on for this process (before the run starts).
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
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
    /// The agent's action has no fast-core command (the runner drops out there).
    pub agent_unmapped: u64,
    /// The agent's command reaches an unported branch of the fast core, or the fast core
    /// turns it away: not a question of the list.
    pub agent_unported: u64,
    pub agent_refused: u64,
    pub agent_in: u64,
    pub agent_miss: u64,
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
    pub samples: Vec<String>,
    pub route_samples: Vec<String>,
}

static STATS: Mutex<BTreeMap<String, StepStats>> = Mutex::new(BTreeMap::new());

thread_local! {
    static BUF: RefCell<Option<Box<(LegalBuf, Scratch)>>> = const { RefCell::new(None) };
}

const SAMPLES: usize = 12;

fn sample(s: &mut StepStats, text: String) {
    if s.samples.len() < SAMPLES {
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

fn contains(buf: &LegalBuf, a: &Action) -> bool {
    let codes = buf.as_slice();
    match a.kind {
        act::MOVE | act::BLITZ_MOVE => {
            let Some(last) = a.path.as_slice().last() else { return false };
            if !last.is_on_pitch() {
                return false;
            }
            let sq = last.index() as u32;
            codes.iter().any(|&c| kind_of(c) == a.kind && sq_of(c) == sq)
        }
        act::USE_SKILL => codes.iter().any(|&c| {
            let d = decode(c, buf);
            d.kind == act::USE_SKILL && (d.a != 0) == (a.a != 0)
        }),
        _ => encode(a).is_some_and(|c| codes.contains(&c)),
    }
}

fn describe(a: &Action) -> String {
    match a.kind {
        act::MOVE | act::BLITZ_MOVE => format!("kind {} path {:?}", a.kind, a.path.as_slice().iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()),
        _ => format!("kind {} a {} b {}", a.kind, a.a, a.b),
    }
}

/// One decision: `m` waits, the agent answers `agent` (mapped; `None`: no command), `g` is
/// the existing engine's game at the same decision when the run is live.
pub fn observe(m: &Machine<Action>, ctx: &Ctx<SeededDice>, agent: Option<&Action>, g: Option<&GameState>) {
    let Some(e) = m.current() else { return };
    let mut key = format!("{:?}", e.step);
    if e.step == ffb_fast::enums::StepId::InitSelecting {
        key.push_str(if ctx.pos.acting.slot == ffb_fast::board::NO_SLOT { " (select)" } else { " (declared)" });
    }
    BUF.with(|cell| {
        let mut cell = cell.borrow_mut();
        let bs = cell.get_or_insert_with(|| Box::new((LegalBuf::new(), Scratch::new())));
        let (buf, scratch) = (&mut bs.0, &mut bs.1);
        let t0 = Instant::now();
        let status = legal::legal(m, ctx, buf, scratch);
        let ns = t0.elapsed().as_nanos();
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
        if status == Status::Listed {
            st.codes = buf.n as u64;
            st.max_n = buf.n as u64;
            // Soundness.
            for i in 0..buf.n {
                let c = buf.codes[i];
                let a = decode(c, buf);
                let route = matches!(a.kind, act::MOVE | act::BLITZ_MOVE);
                if route && a.path.is_empty() || !route && encode(&a) != Some(c) {
                    st.sound_bad_code += 1;
                    sample(&mut st, format!("bad code {c:#x} -> {}", describe(&a)));
                    continue;
                }
                match trial(m, ctx, a, scratch) {
                    Trial::Accepted => st.sound_ok += 1,
                    Trial::Refused => {
                        st.sound_refused += 1;
                        sample(&mut st, format!("refused listed {}", describe(&a)));
                    }
                    Trial::Unported => {
                        st.sound_unported += 1;
                        sample(&mut st, format!("unported listed {}", describe(&a)));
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
                    if contains(buf, a) {
                        st.agent_in = 1;
                    } else if contains(buf, &n) {
                        st.agent_in = 1;
                        st.composite = composite as u64;
                    } else {
                        st.agent_miss = 1;
                        sample(&mut st, format!("miss {} (n {})", describe(a), buf.n));
                    }
                }
                Trial::Accepted => {}
            },
        }
        // Routes against the reference search on the engine's game.
        if let Some(g) = g {
            let moves = buf.as_slice().iter().any(|&c| matches!(kind_of(c), act::MOVE | act::BLITZ_MOVE));
            if status == Status::Listed && moves && buf.routes.masked {
                st.route_masked = 1;
            } else if status == Status::Listed && moves {
                st.route_checks = 1;
                match route_diff(g, buf) {
                    None => st.route_equal = 1,
                    Some(d) => st.route_samples.push(d),
                }
            }
        }
        let mut all = STATS.lock().unwrap();
        merge(all.entry(key).or_default(), st);
    });
}

/// The first difference between the fast route table of `buf` and the reference search on
/// the engine's game, `None` when they agree.
fn route_diff(g: &GameState, buf: &LegalBuf) -> Option<String> {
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
    let mut got: Vec<(i8, i8, usize, u64)> = Vec::new();
    for sq in 0..ffb_fast::geom::SQUARES {
        let mut at = buf.routes.first(sq);
        while let Some(i) = at {
            let (k, next) = buf.routes.cell(i);
            let c = Coord::from_index(sq);
            got.push((c.x, c.y, k, buf.routes.prob(sq, k).unwrap_or(-1.0).to_bits()));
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
    // Every move code decodes to the reference's path.
    for &c in buf.as_slice() {
        if !matches!(kind_of(c), act::MOVE | act::BLITZ_MOVE) {
            continue;
        }
        let a = decode(c, buf);
        let target = Coord::from_index(sq_of(c) as usize);
        let steps = (c & 0x1ff) as usize;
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
    t.agent_unmapped += s.agent_unmapped;
    t.agent_unported += s.agent_unported;
    t.agent_refused += s.agent_refused;
    t.agent_in += s.agent_in;
    t.agent_miss += s.agent_miss;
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
        if t.samples.len() < SAMPLES {
            t.samples.push(x);
        }
    }
    for x in s.route_samples {
        if t.route_samples.len() < SAMPLES {
            t.route_samples.push(x);
        }
    }
}

/// The stats so far, by waiting step.
pub fn stats() -> BTreeMap<String, StepStats> {
    STATS.lock().unwrap().clone()
}

/// The report `fast-bench --diff --legal` writes (`legal.txt`).
pub fn report() -> String {
    let all = stats();
    let mut out = String::new();
    let mut total = StepStats::default();
    writeln!(
        out,
        "step\tdecisions\tlisted\tunsupported\toverflow\tagent_in\tagent_miss\tcomplete%\tcomposite\tagent_unmapped\tagent_unported\tagent_refused\tsound_ok\tsound_refused\tsound_unported\tbad_code\tavg_n\tmax_n\tavg_trials\tavg_ns\tmax_ns\troute_checks\troute_equal\troute_masked\tmax_cells\tmax_layers"
    )
    .unwrap();
    let mut rows: Vec<(&String, &StepStats)> = all.iter().collect();
    rows.sort_by(|a, b| b.1.decisions.cmp(&a.1.decisions));
    for (k, s) in &rows {
        row(&mut out, k, s);
        merge(&mut total, StepStats { samples: Vec::new(), route_samples: Vec::new(), ..(*s).clone() });
    }
    row(&mut out, "TOTAL", &total);
    for (k, s) in &rows {
        for x in &s.samples {
            writeln!(out, "SAMPLE {k}: {x}").unwrap();
        }
        for x in &s.route_samples {
            writeln!(out, "ROUTES {k}: {x}").unwrap();
        }
    }
    out
}

fn row(out: &mut String, k: &str, s: &StepStats) {
    let checked = s.agent_in + s.agent_miss;
    let pct = if checked == 0 { 100.0 } else { 100.0 * s.agent_in as f64 / checked as f64 };
    let per = |x: f64, n: u64| if n == 0 { 0.0 } else { x / n as f64 };
    writeln!(
        out,
        "{k}\t{}\t{}\t{}\t{}\t{}\t{}\t{pct:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{}\t{:.1}\t{:.0}\t{}\t{}\t{}\t{}\t{}\t{}",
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
    )
    .unwrap();
}
