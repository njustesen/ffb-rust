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

/// The engine commands that may map to `a` (the inverse of `runner::action_of`, by trial), at
/// the engine game `game` (a multiple block's targets carry their states from it, as the
/// agents send them).
fn candidates(a: &Action, map: &SlotMap, game: &GameState) -> Vec<EngineAction> {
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
        C::TheFlashingBlade,
        C::BlackInk,
        C::FuriousOutburst,
        C::KickEmBlock,
        C::ViciousVines,
        C::MultipleBlock,
        C::StandUp,
        C::StandUpBlitz,
        C::KickEmBlitz,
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
        // A named re-roll source: the composed names, or a skill's re-roll.
        act::USE_RE_ROLL => {
            for (n, _) in ffb_fast::reroll::COMPOSED_NAMES {
                v.push(EngineAction::UseNamedReRoll { source: n.to_string() });
            }
            for (engine, _) in crate::enum_maps::SKILL_IDS {
                v.push(EngineAction::UseSkillReRoll { skill_id: engine });
            }
        }
        act::USE_SKILL => {
            for (engine, _) in crate::enum_maps::SKILL_IDS {
                if engine as i16 == a.b {
                    v.push(EngineAction::UseSkill { skill_id: engine, use_skill: a.a != 0 });
                }
            }
        }
        act::USE_BRAWLER => v.push(EngineAction::UseBrawler { target_id: None }),
        act::USE_PRO_BLOCK => v.push(EngineAction::UseProReRollForBlock { die_index: a.a.max(0) as usize }),
        act::USE_SINGLE_BLOCK_DIE => {
            if let Some(n) = ffb_fast::steps::block_roll::SOURCE_NAMES.get((a.b - 1).max(0) as usize) {
                v.push(EngineAction::UseSingleBlockDieReRoll { re_roll_source: n.to_string(), die_index: a.a.max(0) as usize });
            }
        }
        act::USE_APOTHECARY => {
            use ffb_model::enums::ApothecaryType as T;
            if let Some(p) = id(a.a) {
                for t in [None, Some(T::Team), Some(T::Wandering), Some(T::Plague)] {
                    v.push(EngineAction::UseApothecary { player_id: p.clone(), use_apothecary: a.b & 1 != 0, apothecary_type: t });
                }
            }
        }
        act::ACKNOWLEDGE => v.push(EngineAction::Acknowledge),
        // Round 5 (the 12-26 merge's kinds).
        act::MULTI_BLOCK => {
            use ffb_fast::steps::multi_block::{pair_slot, STAB};
            use ffb_model::model::block_kind::BlockKind;
            use ffb_model::model::block_target::BlockTarget;
            let mut targets = Vec::new();
            for i in 0..2 {
                let s = pair_slot(a.a, i);
                if s == ffb_fast::board::NO_SLOT {
                    continue;
                }
                let Some(p) = id(s as i16) else { return v };
                let kind = if i == 0 && a.a & STAB != 0 { BlockKind::STAB } else { BlockKind::BLOCK };
                let state = game.game().field_model.player_state(&p);
                targets.push(BlockTarget::new(p, kind, state));
            }
            v.push(EngineAction::MultiBlock { targets });
        }
        act::BLOCK_CHOICE_FOR_TARGET => {
            if let Some(p) = id(a.b) {
                v.push(EngineAction::BlockChoice { die_index: a.a.max(0) as usize, target_id: Some(p) });
            }
        }
        act::RE_ROLL_FOR_TARGET => {
            for r in [Some("DAUNTLESS"), Some("FOUL_APPEARANCE"), None] {
                v.push(EngineAction::UseReRollForTarget { re_rolled_action: r.map(str::to_string), re_roll_source: None, target_id: None });
            }
        }
        act::USE_MULTI_BLOCK_DICE => {
            let dice_indexes: Vec<usize> = (0..a.a.clamp(0, 5)).map(|i| ((a.b >> (3 * i)) & 7) as usize).collect();
            v.push(EngineAction::UseMultiBlockDiceReRoll { dice_indexes });
        }
        act::FURIOUS_OUTBURST_SQUARE => v.push(EngineAction::FuriousOutburstSquare { coord: sq(a.a) }),
        // (m37 r11) The jump's re-roll modifier choice of one skill, for the acting player.
        act::RE_ROLL_MODIFIER_CHOICE => {
            let player_id = game.game().acting_player.player_id.clone();
            for (engine, _) in crate::enum_maps::SKILL_IDS {
                if engine as i16 == a.a {
                    v.push(EngineAction::ReRollModifierChoice {
                        player_id: player_id.clone(),
                        skills: vec![engine],
                        re_rolled_action: Some("JUMP".to_string()),
                    });
                }
            }
        }
        // (12-29) The kinds `runner::action_of` maps that had no inverse here ("no engine
        // inverse" in the eng runs): each is the command action_of reads, by trial.
        act::ARGUE_THE_CALL | act::USE_BRIBE => {
            let ids: Vec<String> = if a.a == 0 { Vec::new() } else { id(a.a - 1).into_iter().collect() };
            v.push(if a.kind == act::ARGUE_THE_CALL {
                EngineAction::ArgueTheCall { player_ids: ids }
            } else {
                EngineAction::UseInducement { inducement_type: Some("bribes".to_string()), card_id: None, player_ids: ids }
            });
        }
        act::ARGUE_PLAYERS | act::BRIBE_PLAYERS | act::MVP_NOMINATION | act::PICK_ME_UP | act::KICKOFF_CHOICE
        | act::DWARFEN_WISDOM_CHOICE => {
            let Some(ids) = a.path.as_slice().iter().map(|c| id(c.x as i16)).collect::<Option<Vec<String>>>() else { return v };
            let choice = |mode: &str| EngineAction::PlayerChoice { player_id: None, player_ids: ids.clone(), mode: mode.to_string() };
            match a.kind {
                act::ARGUE_PLAYERS => v.push(EngineAction::ArgueTheCall { player_ids: ids.clone() }),
                act::BRIBE_PLAYERS => v.push(EngineAction::UseInducement {
                    inducement_type: Some("bribes".to_string()),
                    card_id: None,
                    player_ids: ids.clone(),
                }),
                act::MVP_NOMINATION => v.push(choice("MVP")),
                act::PICK_ME_UP => v.push(choice("PICK_ME_UP")),
                act::KICKOFF_CHOICE => v.push(choice(if a.b != 0 { "CHARGE" } else { "SOLID_DEFENCE" })),
                _ => v.push(choice("DWARFEN_WISDOM")),
            }
        }
        act::SHADOW_CHOICE => {
            let player_id = if a.a == ffb_fast::steps::NO_PLAYER { None } else { id(a.a) };
            let mode = if a.b != 0 { "TENTACLES" } else { "SHADOWING" };
            v.push(EngineAction::PlayerChoice { player_id, player_ids: Vec::new(), mode: mode.to_string() });
        }
        act::SAVAGERY_TARGET => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::PlayerChoice { player_id: Some(p), player_ids: Vec::new(), mode: "ANIMAL_SAVAGERY".to_string() });
            }
        }
        act::BLOODLUST_ACTION => v.push(EngineAction::BloodlustAction { change: a.a != 0 }),
        act::PUNT => v.push(EngineAction::Punt { coord: sq(a.a) }),
        act::PUNT_TO_CROWD => v.push(EngineAction::PuntToCrowd { punt_to_crowd: a.a != 0 }),
        act::PLACE_BALL_SQUARE => v.push(EngineAction::PlaceBallSquare { coord: sq(a.a) }),
        act::HIT_AND_RUN => v.push(EngineAction::HitAndRun { coord: Some(sq(a.a)) }),
        act::TRICKSTER_MOVE => v.push(EngineAction::TricksterMove { coord: sq(a.a) }),
        act::SWOOP => v.push(EngineAction::Swoop { coord: sq(a.a) }),
        act::RAIDING_PARTY_TARGET => v.push(EngineAction::RaidingPartyTarget { coord: sq(a.a) }),
        act::FOUL => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::Foul { target_id: p });
            }
        }
        act::THROW_TEAM_MATE => {
            if let Some(p) = id(a.a) {
                v.push(EngineAction::ThrowTeamMate { player_id: p, coord: sq(a.b) });
            }
        }
        act::SELECT_SKILL => {
            for (engine, _) in crate::enum_maps::SKILL_IDS {
                if engine as i16 == a.a {
                    v.push(EngineAction::SelectSkill { skill_id: engine });
                }
            }
        }
        act::KEYWORD_SELECTION => {
            use ffb_fast::state::keyword;
            let k = a.b as usize;
            let name = if k < keyword::OFFICIAL {
                keyword::NAMES.get(k).map(|n| n.to_string())
            } else {
                map.customs.get(k - keyword::OFFICIAL).cloned()
            };
            if let (Some(p), Some(name)) = (id(a.a), name) {
                v.push(EngineAction::KeywordSelection { player_id: p, keywords: vec![name] });
            }
        }
        act::POSITION_SELECTION => {
            let side = (a.b == 0) as usize;
            if let Some(pos) = map.raise[side].get(a.a.max(0) as usize) {
                v.push(EngineAction::PositionSelection { team_id: map.teams[side].clone(), positions: vec![pos.clone()] });
            }
        }
        act::KICKOFF_RESULT_CHOICE => {
            use ffb_model::enums::KickoffResult as K;
            for result in [
                K::GetTheRef,
                K::TimeOut,
                K::SolidDefence,
                K::HighKick,
                K::CheeringFans,
                K::BrilliantCoaching,
                K::WeatherChange,
                K::QuickSnap,
                K::Charge,
                K::DodgySnack,
                K::PitchInvasion,
            ] {
                v.push(EngineAction::KickOffResultChoice { result });
            }
        }
        _ => {}
    }
    v
}

/// The engine command of `a`: the first candidate that `runner::action_of` maps back to `a`.
fn engine_action(a: &Action, map: &SlotMap, game: &GameState) -> Option<EngineAction> {
    candidates(a, map, game).into_iter().find(|e| action_of(e, map).as_ref() == Some(a))
}

/// (12-30) The engine command played before `a`'s own: the fast core lists the end of a
/// committed, unmoved blitz as one ACKNOWLEDGE at StepInitSelecting (`init_selecting::deselect`
/// waits on the confirmation, which the position implies); the client sends two commands, the
/// deselect (END_PLAYER_ACTION), which opens DialogConfirmEndAction (bb2025 StepInitSelecting
/// :149-154), and its yes, CLIENT_CONFIRM (DialogConfirmEndActionHandler :34-35, taken at
/// :103-106). The engine takes the confirm only while that dialog is up, so the bridge sends
/// the deselect first when it is not.
fn pre_command(a: &Action, step: Option<ffb_fast::enums::StepId>, game: &GameState) -> Option<EngineAction> {
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
    let open = matches!(game.game().dialog_parameter, Some(DialogParameter::ConfirmEndAction(_)));
    (a.kind == act::ACKNOWLEDGE && step == Some(ffb_fast::enums::StepId::InitSelecting) && !open).then_some(EngineAction::EndPlayerAction)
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
    if selfplay_on() {
        return selfplay_game(seed, spec, agent, ledger);
    }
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
                    let Some(ea) = engine_action(&a, mp, &g) else {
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
                    if let Some(p) = pre_command(&a, f.m.current().map(|e| e.step), &g2) {
                        let _ = g2.apply(side, p);
                    }
                    if let Err(e) = g2.apply(side, ea.clone()) {
                        c.engine_refused += 1;
                        if st.samples.len() < SAMPLES {
                            st.samples.push(format!("seed {seed} decision {d}: engine refused {ea:?}: {e}"));
                        }
                        continue;
                    }
                    let same = match halt {
                        // (By the map after the code: it may have raised a player.)
                        Halt::Decision => match mp.covers(g2.game()) {
                            true => compare(&g2, &f2, mp),
                            false => SlotMap::of(g2.game()).and_then(|m| compare(&g2, &f2, &m)),
                        },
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

static SELFPLAY: AtomicU64 = AtomicU64::new(0);

/// `--legal-engine-selfplay`: [`bridge_game`] plays the self-play loop through the engine.
pub fn enable_selfplay() {
    SELFPLAY.store(1, Ordering::Relaxed);
    EVERY.store(1, Ordering::Relaxed);
}

fn selfplay_on() -> bool {
    SELFPLAY.load(Ordering::Relaxed) != 0
}

/// What the engine self-play found.
#[derive(Default)]
struct SelfplayStats {
    games: u64,
    decisions: u64,
    /// Decisions played with a listed code (the others with the agent's command).
    listed_played: u64,
    no_inverse: u64,
    /// (12-29) The decisions of `no_inverse` by waiting step and the kinds of the list (none
    /// of whose 20 picks had an engine command), with an example code.
    no_inverse_at: BTreeMap<String, (u64, String)>,
    out_of_sync: u64,
    ends: BTreeMap<String, u64>,
    findings: Vec<String>,
}

/// The report's class of a listed code the engine played while the fast core halted (not at a
/// decision, the game not over). The fast core's stack ran empty and the engine has no prompt
/// after the code either: both engines stalled at the same place (class B, as
/// `docs/fast/LEGAL_ACTIONS.md` classes them), no fault of the fast core. Any other halt, or an
/// engine that goes on with a prompt: the fast core's fault (class A). Only the label: what is
/// compared and played is the same either way.
fn end_label(h: Halt, engine_prompt_after: bool) -> String {
    if h == Halt::Empty && !engine_prompt_after {
        "fast core Empty, engine without a prompt after it (class B: both stalled)".into()
    } else {
        format!("fast core {h:?}, engine plays it (fast-core fault)")
    }
}

static SP: Mutex<Option<SelfplayStats>> = Mutex::new(None);
const FINDINGS: usize = 400;

/// The self-play loop through the existing engine: the engine game of `spec` from its start,
/// the fast core following it; at each decision the fast core lists, a code is picked as
/// `fast-bench --selfplay` picks (guided), mapped to its engine command and played on both.
/// Where the fast core does not go on with a code (unported, stopped, a different position)
/// or the engine turns it away (an error, or the state unchanged), the finding is recorded with
/// the seed and the decision; the main line then goes on with the agent's command.
fn selfplay_game(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    use ffb_fast::legal::selfplay::{pick_at, Pick, Rng};
    let mut g = new_oracle_game_with(seed, spec, &[]);
    let mut player = Player::new(agent, seed);
    let mut fast: Option<Fast> = None;
    let mut map: Option<SlotMap> = None;
    let mut fx = Box::new(Fx::new());
    let mut buf = Box::new(LegalBuf::new());
    let mut scratch = Box::new(Scratch::new());
    let mut rng = Rng(seed ^ 0x5e1f_91a7);
    let mut actions: Vec<(TeamSide, EngineAction)> = Vec::new();
    // The fast step and code of the last listed codes played (newest last), for the findings.
    let mut trail: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut st = SelfplayStats { games: 1, ..SelfplayStats::default() };
    let name = format!("{} v {}", spec.home.name, spec.away.name);
    ledger.games += 1;
    let mut end = "capped".to_string();
    for d in 0..DECISION_LIMIT {
        if g.is_finished() {
            end = "over".into();
            break;
        }
        // (The engine offers no prompt where its step waits for a command no prompt names, as
        // after a block declared without its defender: the fast core's list goes on there.)
        if g.current_prompt().is_none() && fast.is_none() {
            end = "engine without prompt".into();
            break;
        }
        ledger.decisions += 1;
        st.decisions += 1;
        if !map.as_ref().is_some_and(|m| m.covers(g.game())) {
            map = SlotMap::of(g.game()).ok();
        }
        let Some(mp) = map.as_ref() else {
            end = "no slot map".into();
            break;
        };
        match &fast {
            Some(f) => {
                if compare(&g, f, mp).is_err() {
                    st.out_of_sync += 1;
                    fast = None;
                }
            }
            None => fast = enter(&g, seed, mp).ok(),
        }
        let side = g.active_side();
        let mut played: Option<EngineAction> = None;
        if let Some(f) = fast.as_ref() {
            let step = f.m.current().map(|e| e.step);
            if legal::legal(&f.m, &f.ctx, &mut buf, &mut scratch) == Status::Listed && buf.n > 0 {
                // A code with an engine command: up to 20 picks.
                let mut picked = None;
                for _ in 0..20 {
                    let code = pick_at(buf.as_slice(), &f.ctx.pos, step.unwrap_or(ffb_fast::enums::StepId::InitSelecting), Pick::Guided, &mut rng);
                    let a = decode(code, &buf);
                    if engine_action(&a, mp, &g).is_some() {
                        picked = Some(code);
                        break;
                    }
                }
                let code = picked.unwrap_or(buf.as_slice()[0]);
                let a = decode(code, &buf);
                match engine_action(&a, mp, &g) {
                    None => {
                        st.no_inverse += 1;
                        let mut kinds: Vec<u8> = buf.as_slice().iter().map(|&c| kind_of(c)).collect();
                        kinds.sort_unstable();
                        kinds.dedup();
                        let key = format!("{step:?} kinds {kinds:?} prompt {:?}", g.current_prompt().map(|p| format!("{p:?}").chars().take(60).collect::<String>()));
                        let e = st.no_inverse_at.entry(key).or_insert((0, String::new()));
                        e.0 += 1;
                        if e.1.is_empty() {
                            e.1 = format!("seed {seed} decision {d} {}", crate::legal_probe::describe(&a));
                        }
                    }
                    Some(ea) => {
                        let mut f2 = Fast { m: f.m, ctx: ffb_fast::rules::Ctx { pos: f.ctx.pos, dice: f.ctx.dice.clone(), path: f.ctx.path } };
                        let halt = f2.m.apply::<Rules>(&mut f2.ctx, a, &mut fx);
                        let hash = g.state_hash();
                        if let Some(p) = pre_command(&a, step, &g) {
                            if g.apply(side, p.clone()).is_ok() {
                                actions.push((side, p));
                            }
                        }
                        // (An unchanged parity hash is no proof the engine ignored the command:
                        // the hash leaves out some fields; the positions are compared below.)
                        let engine = match g.apply(side, ea.clone()) {
                            Err(e) => Err(format!("refuses: {e}")),
                            Ok(_) => Ok(()),
                        };
                        let head = format!(
                            "{name} seed {seed} decision {d} step {step:?} side {side:?} code {code:#x} ({}) engine command {ea:?}; trail {trail:?}",
                            crate::legal_probe::describe(&a)
                        );
                        trail.push_back(format!("{step:?} {} acting {}", crate::legal_probe::describe(&a), f.ctx.pos.acting.slot));
                        // FFB_ESP_TRAIL (read once): every code played, with the turn mode and
                        // the fast machine as the code meets it, on stderr.
                        static ESP_TRAIL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                        if *ESP_TRAIL.get_or_init(|| std::env::var_os("FFB_ESP_TRAIL").is_some()) {
                            eprintln!(
                                "TRAIL {seed} d {d} {step:?} {} acting {} | at {:?} tm {:?} last {:?} thrower {} home_playing {} engine {:?}",
                                crate::legal_probe::describe(&a),
                                f.ctx.pos.acting.slot,
                                f.m.current().map(|e| e.step),
                                f.ctx.pos.g.turn_mode,
                                f.ctx.pos.g.last_turn_mode,
                                f.ctx.pos.g.thrower,
                                f.ctx.pos.g.home_playing,
                                ea
                            );
                        }
                        if trail.len() > 6 {
                            trail.pop_front();
                        }
                        match (&engine, halt) {
                            (Err(e), _) => {
                                *st.ends.entry("engine turns the listed code away (list fault)".into()).or_default() += 1;
                                st.findings.push(format!("LIST {head}: engine {e}; fast {halt:?}"));
                                if e.starts_with("ignores") {
                                    // Applied, with no effect: part of the line.
                                    actions.push((side, ea.clone()));
                                } else if g.state_hash() != hash {
                                    // A refused command may have left the engine anywhere: play
                                    // the game again to here.
                                    match replay(seed, spec, &actions) {
                                        Some(r) => g = r,
                                        None => {
                                            end = "replay failed".into();
                                            break;
                                        }
                                    }
                                }
                            }
                            (Ok(()), Halt::Decision) => {
                                // The code may have raised a player (the engine adds him at the
                                // end of his team's list, the fast core in the slot after the
                                // last): compare by the game's map after the code.
                                let after = if mp.covers(g.game()) { None } else { SlotMap::of(g.game()).ok() };
                                if let Err(e) = compare(&g, &f2, after.as_ref().unwrap_or(mp)) {
                                    let e: String = e.chars().take(4000).collect();
                                    *st.ends.entry("positions differ after the code".into()).or_default() += 1;
                                    st.findings.push(format!("DIFFER {head}: {e}"));
                                }
                                fast = Some(f2);
                                played = Some(ea);
                                st.listed_played += 1;
                            }
                            (Ok(()), _) if g.is_finished() => {
                                fast = Some(f2);
                                played = Some(ea);
                                st.listed_played += 1;
                            }
                            (Ok(()), h) => {
                                let prompt = g.current_prompt().map(|p| format!("{p:?}").chars().take(160).collect::<String>());
                                *st.ends.entry(end_label(h, prompt.is_some())).or_default() += 1;
                                // The state before the code (class B: where the stack ran out).
                                let steps: Vec<_> = f.m.stack.entries().iter().map(|e| e.step).collect();
                                st.findings.push(format!(
                                    "FAST {head}: fast {h:?}, engine plays it (prompt after: {prompt:?}); before: turn_mode {:?} last {:?} acting {} {:?} current {:?} stack {steps:?}; engine after: turn_mode {:?} last {:?}",
                                    f.ctx.pos.g.turn_mode,
                                    f.ctx.pos.g.last_turn_mode,
                                    f.ctx.pos.acting.slot,
                                    f.ctx.pos.acting.action,
                                    step,
                                    g.game().turn_mode,
                                    g.game().last_turn_mode,
                                ));
                                fast = None;
                                played = Some(ea);
                                st.listed_played += 1;
                            }
                        }
                    }
                }
            }
        }
        if let Some(ea) = played {
            actions.push((side, ea));
        } else {
            // The agent's command on both engines.
            if g.is_finished() {
                continue;
            }
            if g.current_prompt().is_none() {
                end = "engine without prompt, no listed code played".into();
                // What the fast core waited for (a list without an engine command, or none).
                let detail = match fast.as_ref() {
                    None => "fast core not in step".to_string(),
                    Some(f) => {
                        let ls = legal::legal(&f.m, &f.ctx, &mut buf, &mut scratch);
                        let codes: Vec<String> = buf.as_slice().iter().take(12).map(|&c| crate::legal_probe::describe(&decode(c, &buf))).collect();
                        format!(
                            "fast step {:?} payload {:?} list {ls:?} n {} turn_mode {:?} acting {} {:?}; first codes {codes:?}",
                            f.m.current().map(|e| e.step),
                            f.m.current().map(|e| e.p),
                            buf.n,
                            f.ctx.pos.g.turn_mode,
                            f.ctx.pos.acting.slot,
                            f.ctx.pos.acting.action
                        )
                    }
                };
                st.findings.push(format!("NOLIST {name} seed {seed} decision {d}: {detail}"));
                break;
            }
            let side = g.active_side();
            let action = player.act(&g);
            let mut fast_halt = None;
            if let Some(f) = fast.as_mut() {
                // FFB_ESP_DUMP (read once): the machine before the action is kept only then.
                static ESP_DUMP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                let pre = if *ESP_DUMP.get_or_init(|| std::env::var_os("FFB_ESP_DUMP").is_some()) { Some(f.m) } else { None };
                match action_of(&action, mp) {
                    Some(a) => match f.m.apply::<Rules>(&mut f.ctx, a, &mut fx) {
                        Halt::Decision => {}
                        h => {
                            if let Some(pre) = &pre {
                                eprintln!(
                                    "ESP_DUMP {name} seed {seed} decision {d} halt {h:?} action {a:?}\n pre current {:?}\n pre stack {:?}",
                                    pre.current(),
                                    pre.stack.entries()
                                );
                                eprintln!(
                                    "ESP_DUMP after\n current {:?}\n stack {:?}\n acting {:?}\n g {:?}",
                                    f.m.current(),
                                    f.m.stack.entries(),
                                    f.ctx.pos.acting,
                                    f.ctx.pos.g
                                );
                            }
                            fast_halt = Some(h);
                            fast = None;
                        }
                    },
                    None => fast = None,
                }
            }
            if g.apply(side, action.clone()).is_err() {
                end = "engine refused the agent".into();
                break;
            }
            if let Some(h) = fast_halt.filter(|_| !g.is_finished()) {
                let prompt = g.current_prompt().map(|p| format!("{p:?}").chars().take(160).collect::<String>());
                *st.ends.entry(format!("fast core {h:?} on the agent's command, engine goes on: {}", prompt.is_some())).or_default() += 1;
                st.findings.push(format!("FAST-AGENT {name} seed {seed} decision {d} side {side:?} agent command {action:?}: fast {h:?}, engine prompt after: {prompt:?}"));
            }
            actions.push((side, action));
        }
    }
    *st.ends.entry(format!("game end: {end}")).or_default() += 1;
    if end != "over" {
        let last: Vec<String> = actions.iter().rev().take(4).map(|(s, a)| format!("{s:?} {a:?}")).collect();
        st.findings.push(format!("GAME {name} seed {seed}: {end} after {} decisions ({} engine actions); last (newest first) {last:?}", st.decisions, actions.len()));
    }
    let mut all = SP.lock().unwrap();
    let t = all.get_or_insert_with(SelfplayStats::default);
    t.games += st.games;
    t.decisions += st.decisions;
    t.listed_played += st.listed_played;
    t.no_inverse += st.no_inverse;
    for (k, (n, ex)) in st.no_inverse_at {
        let e = t.no_inverse_at.entry(k).or_insert((0, ex));
        e.0 += n;
    }
    t.out_of_sync += st.out_of_sync;
    for (k, v) in st.ends {
        *t.ends.entry(k).or_default() += v;
    }
    for f in st.findings {
        if t.findings.len() < FINDINGS {
            t.findings.push(f);
        }
    }
}

/// (12-29) What fails a certification engine self-play (`--legal-engine-selfplay --cert`): a
/// listed code with no engine command ("no engine inverse"; the list of codes allowed to have
/// none is empty), a fast core out of sync with the engine, or a game that ended on a fast-core
/// fault. `None`: none of them.
pub fn selfplay_cert_failure() -> Option<String> {
    let all = SP.lock().unwrap();
    let t = all.as_ref()?;
    let faults: u64 = t.ends.iter().filter(|(k, _)| k.contains("fast-core fault")).map(|(_, v)| *v).sum();
    (t.no_inverse + t.out_of_sync + faults > 0)
        .then(|| format!("no engine inverse {} fast out of sync {} fast-core faults {faults}", t.no_inverse, t.out_of_sync))
}

/// The engine self-play report (`engine_selfplay.txt`).
pub fn selfplay_report() -> String {
    let all = SP.lock().unwrap();
    let Some(t) = all.as_ref() else { return "no games\n".into() };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "games {} decisions {} played with a listed code {} no engine inverse {} fast out of sync {}",
        t.games, t.decisions, t.listed_played, t.no_inverse, t.out_of_sync
    );
    for (k, (n, ex)) in &t.no_inverse_at {
        let _ = writeln!(out, "NOINV {n:>8} {k} | {ex}");
    }
    for (k, v) in &t.ends {
        let _ = writeln!(out, "END {v:>8} {k}");
    }
    for f in &t.findings {
        let _ = writeln!(out, "{f}");
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The self-play report's ends: the fast core's empty stack where the engine has no prompt
    /// after the code either is class B (both stalled); an empty stack where the engine goes on,
    /// or an unported step, is the fast core's fault.
    #[test]
    fn an_empty_stack_with_no_engine_prompt_is_class_b() {
        let b = end_label(Halt::Empty, false);
        assert!(b.contains("class B") && !b.contains("fault"), "{b}");
        assert_eq!(end_label(Halt::Empty, true), "fast core Empty, engine plays it (fast-core fault)");
        let u = end_label(Halt::Unported(ffb_fast::enums::StepId::Pass), false);
        assert!(u.contains("fast-core fault") && u.contains("Unported(Pass)"), "{u}");
        assert!(end_label(Halt::Overflow, false).contains("fast-core fault"));
    }
}
