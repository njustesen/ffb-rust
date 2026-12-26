//! The legal lists through the existing engine (F13, `docs/fast/LEGAL_ACTIONS.md`):
//! `fast-bench --diff --legal-bridge N` plays each game live with its agent, the fast core
//! following it (as `runner::diff_game_on` does), and at every N-th decision the fast core
//! lists takes up to [`PER`] of the listed codes, spread over the list, and plays each on the
//! engine: the engine game is played again from its start to this decision (it cannot be
//! copied), the code's engine command is applied there, and the fast core applies the code on a
//! copy of its machine. The code is sound through the bridge when the engine takes the command
//! and both engines then stand on the same position (`runner::compare`).
//!
//! A code whose kind has no engine command here (the inverse of `runner::action_of` is made by
//! trying the engine commands that map to the code's kind) is counted as such, not checked.

use crate::convert::SlotMap;
use crate::harness::{AgentKind, Player};
use crate::jobs::{new_oracle_game_with, GameSpec};
use crate::runner::{action_of, compare, enter, Fast, Ledger, Rules};
use ffb_engine::action::{Action as EngineAction, PlayerActionChoice};
use ffb_engine::game_engine::GameEngine;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::step::GameState;
use ffb_fast::geom::Coord;
use ffb_fast::legal::{self, decode, kind_of, LegalBuf, Scratch, Status};
use ffb_fast::machine::{Fx, Halt};
use ffb_fast::rules::{act, Action};
use ffb_model::types::FieldCoordinate;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Codes checked at a sampled decision.
pub const PER: usize = 8;
const DECISION_LIMIT: usize = 20_000;
const SAMPLES: usize = 40;

static EVERY: AtomicU64 = AtomicU64::new(0);

/// Checks every `every`-th decision (0: off).
pub fn enable(every: u64) {
    EVERY.store(every, Ordering::Relaxed);
}

pub fn on() -> bool {
    EVERY.load(Ordering::Relaxed) > 0
}

/// What the checks found, by action kind.
#[derive(Default, Clone)]
pub struct Counts {
    pub codes: u64,
    /// No engine command maps to the code.
    pub no_inverse: u64,
    /// The fast core does not play the code (an unported branch).
    pub fast_unported: u64,
    pub engine_refused: u64,
    pub equal: u64,
    pub differ: u64,
}

#[derive(Default)]
struct Stats {
    games: u64,
    decisions: u64,
    sampled: u64,
    /// The replayed engine game was not at the position the live one was.
    replay_mismatch: u64,
    by_kind: BTreeMap<u8, Counts>,
    samples: Vec<String>,
}

static STATS: Mutex<Option<Stats>> = Mutex::new(None);

/// The engine commands that may map to `a` (the inverse of `runner::action_of`, by trial).
fn candidates(a: &Action, map: &SlotMap) -> Vec<EngineAction> {
    let id = |s: i16| -> Option<String> { u8::try_from(s).ok().and_then(|s| map.id(s)).map(str::to_string) };
    let fc = |c: Coord| FieldCoordinate::new(c.x as i32, c.y as i32);
    let sq = |packed: i16| fc(Coord::unpack(packed));
    let mut v = Vec::new();
    use PlayerActionChoice as C;
    const CHOICES: &[PlayerActionChoice] = &[
        C::Move,
        C::Blitz,
        C::Block,
        C::Pass,
        C::HailMaryPass,
        C::HandOff,
        C::ThrowTeamMate,
        C::KickTeamMate,
        C::ThrowBomb,
        C::HypnoticGaze,
        C::ThrowKeg,
        C::PassMove,
        C::HandOffMove,
        C::PassMoveFired,
        C::HandOffMoveFired,
        C::Punt,
        C::SecureTheBall,
        C::WisdomOfTheWhiteDwarf,
        C::RaidingParty,
        C::AutoGazeZoat,
        C::BalefulHex,
        C::ThenIStartedBlastin,
        C::Treacherous,
        C::Stab,
        C::ProjectileVomit,
        C::BreatheFire,
        C::Chainsaw,
        C::Chomp,
        C::Foul,
        C::AllYouCanEat,
        C::IncorporealMove,
        C::ShotToNothing,
        C::ShotToNothingFired,
    ];
    match a.kind {
        act::ACTIVATE | act::ACTIVATE_WITH_TARGET | act::ACTIVATE_BLOCK | act::ACTIVATE_SKILL_MOVE => {
            let Some(p) = id(a.a) else { return v };
            let target = match a.kind {
                act::ACTIVATE_WITH_TARGET | act::ACTIVATE_SKILL_MOVE => id((a.b & !act::FIRED) >> 8),
                act::ACTIVATE_BLOCK => id(a.b),
                _ => None,
            };
            for &choice in CHOICES {
                v.push(EngineAction::ActivatePlayer { player_id: p.clone(), player_action: choice, block_defender_id: None });
                if target.is_some() {
                    v.push(EngineAction::ActivatePlayer { player_id: p.clone(), player_action: choice, block_defender_id: target.clone() });
                }
            }
        }
        act::MOVE | act::BLITZ_MOVE => {
            let path: Vec<FieldCoordinate> = a.path.as_slice().iter().map(|c| fc(*c)).collect();
            v.push(if a.kind == act::MOVE { EngineAction::Move { path } } else { EngineAction::BlitzMove { path } });
        }
        act::END_TURN => v.push(EngineAction::EndTurn),
        act::END_PLAYER_ACTION => v.push(EngineAction::EndPlayerAction),
        act::CONFIRM_SETUP => v.push(EngineAction::ConfirmSetup),
        act::DECLARE_JUMP => v.push(EngineAction::DeclareJump),
        act::PLACE_PLAYER => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::PlacePlayer { player_id: p, coord: sq(a.b) });
            }
        }
        act::COIN_CHOICE => v.push(EngineAction::CoinChoice { heads: a.a != 0 }),
        act::RECEIVE_CHOICE => v.push(EngineAction::ReceiveChoice { receive: a.a != 0 }),
        act::KICK_BALL => v.push(EngineAction::KickBall { coord: sq(a.a) }),
        act::TOUCHBACK => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::Touchback { player_id: p });
            }
        }
        act::BLOCK => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::Block { defender_id: p });
            }
        }
        act::BLOCK_CHOICE => v.push(EngineAction::BlockChoice { die_index: a.a.max(0) as usize, target_id: None }),
        act::PUSH_TO => v.push(EngineAction::PushTo { coord: sq(a.a) }),
        act::FOLLOWUP => v.push(EngineAction::FollowUp { follow_up: a.a != 0 }),
        act::USE_RE_ROLL if a.a == 0 => v.push(EngineAction::UseReRoll { use_reroll: true }),
        act::DECLINE_RE_ROLL => v.push(EngineAction::UseReRoll { use_reroll: false }),
        act::PASS => v.push(EngineAction::Pass { coord: sq(a.a) }),
        act::HAND_OFF => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::HandOff { receiver_id: p });
            }
        }
        act::SELECT_PLAYER => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::SelectPlayer { player_id: p });
            }
        }
        act::SELECT_NONE => v.push(EngineAction::SelectPlayer { player_id: String::new() }),
        act::INTERCEPT => v.push(EngineAction::Intercept { attempt: a.a != 0 }),
        act::PICK_UP_CHOICE => v.push(EngineAction::PickUpChoice { pick_up: a.a != 0 }),
        _ => {}
    }
    v
}

/// The engine command of `a`: the first candidate that `runner::action_of` maps back to `a`.
fn engine_action(a: &Action, map: &SlotMap) -> Option<EngineAction> {
    candidates(a, map).into_iter().find(|e| action_of(e, map).as_ref() == Some(a))
}

/// The engine game of `spec` played again through `actions`.
fn replay(seed: u64, spec: &GameSpec, actions: &[(TeamSide, EngineAction)]) -> Option<GameState> {
    let mut g = new_oracle_game_with(seed, spec, &[]);
    for (side, a) in actions {
        if g.apply(*side, a.clone()).is_err() {
            return None;
        }
    }
    Some(g)
}

/// One game with the bridge checks (see the module).
pub fn bridge_game(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    let every = EVERY.load(Ordering::Relaxed).max(1) as usize;
    let mut g = new_oracle_game_with(seed, spec, &[]);
    let mut player = Player::new(agent, seed);
    let mut actions: Vec<(TeamSide, EngineAction)> = Vec::new();
    let mut fast: Option<Fast> = None;
    let mut map: Option<SlotMap> = None;
    let mut fx = Box::new(Fx::new());
    let mut buf = Box::new(LegalBuf::new());
    let mut scratch = Box::new(Scratch::new());
    let mut st = Stats { games: 1, ..Stats::default() };
    ledger.games += 1;
    for d in 0..DECISION_LIMIT {
        if g.is_finished() || g.current_prompt().is_none() {
            break;
        }
        ledger.decisions += 1;
        st.decisions += 1;
        if !map.as_ref().is_some_and(|m| m.covers(g.game())) {
            map = SlotMap::of(g.game()).ok();
        }
        let Some(mp) = map.as_ref() else { break };
        match &fast {
            Some(f) => {
                if compare(&g, f, mp).is_err() {
                    fast = None;
                }
            }
            None => fast = enter(&g, seed, mp).ok(),
        }
        let side = g.active_side();
        let action = player.act(&g);
        if let Some(f) = fast.as_ref().filter(|_| d % every == 0) {
            if legal::legal(&f.m, &f.ctx, &mut buf, &mut scratch) == Status::Listed && buf.n > 0 {
                st.sampled += 1;
                let n = buf.n;
                let take = n.min(PER);
                let hash = g.state_hash();
                for i in 0..take {
                    let code = buf.as_slice()[i * n / take];
                    let a = decode(code, &buf);
                    let c = st.by_kind.entry(kind_of(code)).or_default();
                    c.codes += 1;
                    let Some(ea) = engine_action(&a, mp) else {
                        c.no_inverse += 1;
                        continue;
                    };
                    let mut f2 = Fast { m: f.m, ctx: ffb_fast::rules::Ctx { pos: f.ctx.pos, dice: f.ctx.dice.clone(), path: f.ctx.path } };
                    let halt = f2.m.apply::<Rules>(&mut f2.ctx, a, &mut fx);
                    if matches!(halt, Halt::Unported(_) | Halt::Overflow) {
                        c.fast_unported += 1;
                        continue;
                    }
                    let Some(mut g2) = replay(seed, spec, &actions) else {
                        st.replay_mismatch += 1;
                        continue;
                    };
                    if g2.state_hash() != hash {
                        st.replay_mismatch += 1;
                        continue;
                    }
                    let c = st.by_kind.entry(kind_of(code)).or_default();
                    if let Err(e) = g2.apply(side, ea.clone()) {
                        c.engine_refused += 1;
                        if st.samples.len() < SAMPLES {
                            st.samples.push(format!("seed {seed} decision {d}: engine refused {ea:?}: {e}"));
                        }
                        continue;
                    }
                    let same = match halt {
                        Halt::Decision => compare(&g2, &f2, mp),
                        _ if g2.is_finished() => Ok(()),
                        _ => Err(format!("the fast game ended ({halt:?}), the engine's did not")),
                    };
                    match same {
                        Ok(()) => c.equal += 1,
                        Err(e) => {
                            c.differ += 1;
                            if st.samples.len() < SAMPLES {
                                let e: String = e.chars().take(300).collect();
                                st.samples.push(format!("seed {seed} decision {d}: {ea:?}: {e}"));
                            }
                        }
                    }
                }
            }
        }
        // The main line: the agent's action on both engines.
        if let Some(f) = fast.as_mut() {
            match action_of(&action, mp) {
                Some(a) => {
                    if !matches!(f.m.apply::<Rules>(&mut f.ctx, a, &mut fx), Halt::Decision) {
                        fast = None;
                    }
                }
                None => fast = None,
            }
        }
        if g.apply(side, action.clone()).is_err() {
            break;
        }
        actions.push((side, action));
    }
    let mut all = STATS.lock().unwrap();
    let t = all.get_or_insert_with(Stats::default);
    t.games += st.games;
    t.decisions += st.decisions;
    t.sampled += st.sampled;
    t.replay_mismatch += st.replay_mismatch;
    for (k, c) in st.by_kind {
        let e = t.by_kind.entry(k).or_default();
        e.codes += c.codes;
        e.no_inverse += c.no_inverse;
        e.fast_unported += c.fast_unported;
        e.engine_refused += c.engine_refused;
        e.equal += c.equal;
        e.differ += c.differ;
    }
    for s in st.samples {
        if t.samples.len() < SAMPLES {
            t.samples.push(s);
        }
    }
}

/// The report (`bridge.txt`).
pub fn report() -> String {
    let all = STATS.lock().unwrap();
    let Some(t) = all.as_ref() else { return "no games\n".into() };
    let mut out = String::new();
    writeln!(
        out,
        "games {} decisions {} sampled decisions {} (every {}, up to {PER} codes each) replay mismatches {}",
        t.games,
        t.decisions,
        t.sampled,
        EVERY.load(Ordering::Relaxed),
        t.replay_mismatch
    )
    .unwrap();
    writeln!(out, "kind\tcodes\tno_inverse\tfast_unported\tengine_refused\tequal\tdiffer").unwrap();
    let mut total = Counts::default();
    for (k, c) in &t.by_kind {
        writeln!(out, "{k}\t{}\t{}\t{}\t{}\t{}\t{}", c.codes, c.no_inverse, c.fast_unported, c.engine_refused, c.equal, c.differ).unwrap();
        total.codes += c.codes;
        total.no_inverse += c.no_inverse;
        total.fast_unported += c.fast_unported;
        total.engine_refused += c.engine_refused;
        total.equal += c.equal;
        total.differ += c.differ;
    }
    let c = &total;
    writeln!(out, "TOTAL\t{}\t{}\t{}\t{}\t{}\t{}", c.codes, c.no_inverse, c.fast_unported, c.engine_refused, c.equal, c.differ).unwrap();
    for s in &t.samples {
        writeln!(out, "SAMPLE {s}").unwrap();
    }
    out
}
