//! The match build and the start (P2, P3, P5, P6, P8): two teams and the options become the
//! fast core's position as `GameState::new_full_pregame` holds the game before the start
//! sequence runs (`Game::new`, the options, `UtilBox::box_all_players_at_game_start`), then the
//! bb2025 start sequence runs on the fast core's own steps to the first decision.
//!
//! Every function names what of the bridge (`ffb-fast-bridge/src/convert.rs`) it builds without
//! the engine; the bridge tests hold the two equal.

use crate::data25::{self, id};
use crate::options::Options;
use crate::tables::{Kw, Proto};
use crate::team::{self, TeamSpec};
use ffb_fast::board::{Board, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use ffb_fast::dice::SeededDice;
use ffb_fast::enums::{GameStatus, TurnMode};
use ffb_fast::geom::{Coord, Path, RSV_AWAY_X, RSV_HOME_X};
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::players::{build_grants, Players, Raise, Table, TableX, RAISE_CANDIDATES};
use ffb_fast::props::{prop, PropSet};
use ffb_fast::pstate::{PState, RESERVE};
use ffb_fast::rules::{Action, Bb25, Ctx};
use ffb_fast::state::{chainsaw_turnover, keyword, opt, pg, PlayerData, Position, Pregame, SkillSet};
use ffb_fast::steps::{buy_inducements_start, init_start_game};

/// The special rules the start reads, by the names the engine compares.
const SWARMING: &str = "Swarming";
const BRIBERY_AND_CORRUPTION: &str = "Bribery and Corruption";
const MASTERS_OF_UNDEATH: &str = "Masters of Undeath";

/// The slots and keyword numbers of a match (`convert::SlotMap`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slots {
    /// Per slot the player id; empty for an unused slot (home from slot 0, away from 32).
    pub ids: Vec<String>,
    /// The custom keywords of the players of the two teams (`key(name)`), sorted, no repeats.
    pub customs: Vec<String>,
    /// Per team the ids of its raise positions, the engine's order.
    pub raise: [Vec<String>; 2],
}

impl Slots {
    /// `SlotMap::of`.
    pub fn of(home: &TeamSpec, away: &TeamSpec) -> Result<Slots, String> {
        let mut ids = vec![String::new(); SLOTS];
        let mut customs: Vec<String> = Vec::new();
        for (base, t) in [(0, home), (TEAM_SLOTS, away)] {
            if t.players.len() > TEAM_SLOTS {
                return Err(format!("team {} has {} players, above {TEAM_SLOTS} slots", t.id, t.players.len()));
            }
            for (i, p) in t.players.iter().enumerate() {
                ids[base + i] = p.id.clone();
                for k in team::team_proto(p.pos).keywords {
                    if let Kw::Custom(c) = k {
                        customs.push(c.to_string());
                    }
                }
            }
        }
        customs.sort();
        customs.dedup();
        let raise = [home, away].map(|t| match t.roster_row() {
            Some(r) => r.raise.iter().map(|&i| team::position(i).id.to_string()).collect(),
            None => Vec::new(),
        });
        Ok(Slots { ids, customs, raise })
    }

    /// `SlotMap::id_rank`.
    pub fn id_rank(&self) -> [u8; SLOTS] {
        let mut order: Vec<usize> = (0..SLOTS).collect();
        order.sort_by(|&a, &b| (self.ids[a].is_empty(), &self.ids[a], a).cmp(&(self.ids[b].is_empty(), &self.ids[b], b)));
        let mut rank = [0u8; SLOTS];
        for (r, &s) in order.iter().enumerate() {
            rank[s] = r as u8;
        }
        rank
    }

    /// `SlotMap::keyword`.
    pub fn keyword(&self, k: &Kw) -> Option<u8> {
        match k {
            Kw::Off(i) => Some(*i),
            Kw::Custom(c) => {
                let i = self.customs.iter().position(|x| x == c)?;
                (i < keyword::CUSTOMS).then_some((keyword::OFFICIAL + i) as u8)
            }
            Kw::NoName => None,
        }
    }
}

/// `convert::player_data` of a player made from `proto`.
pub fn player_data(proto: &Proto, slots: &Slots) -> PlayerData {
    let mut d = PlayerData::new(proto.stats, SkillSet(proto.skills), PropSet::EMPTY);
    d.base_agility = proto.base_agility;
    d.base_strength = proto.base_strength;
    d.lineman = proto.lineman;
    d.thrall = proto.thrall;
    d.can_pass = proto.can_pass;
    d.niggling = proto.niggling;
    let unheld = keyword::UNHELD;
    for k in proto.get_even {
        d.get_even |= slots.keyword(k).map_or(unheld, |i| 1u64 << i);
    }
    for k in proto.hates {
        if let Some(i) = slots.keyword(k) {
            d.hates |= 1u64 << i;
        }
    }
    for k in proto.keywords {
        d.keywords |= slots.keyword(k).map_or(unheld, |i| 1u64 << i);
    }
    if proto.animosity {
        d.animosity_all = proto.animosity_all;
        for k in proto.animosity_parts {
            match slots.keyword(k) {
                Some(i) => d.animosity |= 1u64 << i,
                None if slots.customs.len() > keyword::CUSTOMS => d.animosity |= unheld,
                None => {}
            }
        }
    }
    d.mighty_blow = proto.mighty_blow;
    d.blood_lust = proto.blood_lust;
    d.weapon_penalty = proto.weapon_penalty;
    d.loner = proto.loner;
    d
}

/// The player modifier of a stat increase (bb2025: the bb2020 AG, PA, ST modifiers and the
/// mixed MA, AV ones) on stats `cur` of a player of position stats `pos`; `stat` is a
/// `skill_flag::STAT_*` (0: no change).
pub fn raise_stat(stat: u8, pos: [i8; 5], cur: [i8; 5]) -> [i8; 5] {
    use crate::tables::skill_flag as f;
    let mut s = cur;
    match stat {
        f::STAT_MA => s[0] = 9.min(pos[0] + 2).min(cur[0] + 1),
        f::STAT_ST => s[1] = 8.min(pos[1] + 2).min(cur[1] + 1),
        f::STAT_AG => s[2] = 1.max(pos[2] - 2).max(cur[2] - 1),
        f::STAT_PA => s[3] = if cur[3] <= 0 { 6 } else { 1.max(pos[3] - 2).max(cur[3] - 1) },
        f::STAT_AV => s[4] = 11.min(pos[4] + 2).min(cur[4] + 1),
        _ => {}
    }
    s
}

/// A skill value as `Player` reads it: trimmed, a trailing '+' dropped, an integer.
fn int_value(v: Option<&str>) -> Option<i32> {
    v.and_then(|v| v.trim().trim_end_matches('+').parse::<i32>().ok())
}

fn small(v: i32, what: &str) -> Result<i8, String> {
    i8::try_from(v).map_err(|_| format!("{what} {v} out of range"))
}

/// `Player::get_skill_value_int(skill, default)` over the skill entries.
fn skill_value_int(entries: &[(u8, Option<&str>)], skill: u8, default: i32) -> i32 {
    entries.iter().find(|(s, _)| *s == skill).and_then(|(_, v)| int_value(*v)).unwrap_or(default)
}

/// `Player::get_skill_int_value(property)` over the skill entries, the property a
/// `skill_flag` bit.
fn skill_int_value(entries: &[(u8, Option<&str>)], flag: u8) -> i32 {
    use crate::tables::skill_flag as f;
    let has = |s: u8| data25::SKILLS[s as usize].flags & flag != 0;
    let mut matching = entries.iter().filter(|(s, _)| has(*s));
    let Some(&(first, _)) = matching.clone().next() else { return 0 };
    if data25::SKILLS[first as usize].flags & f::ROLL != 0 {
        let rolls = matching.clone().filter(|(s, _)| *s == first).filter_map(|(_, v)| int_value(*v));
        if rolls.clone().count() > 1 {
            return rolls.min().expect("two values");
        }
    }
    matching.find_map(|(_, v)| int_value(*v)).unwrap_or(data25::SKILLS[first as usize].default as i32)
}

/// The proto of a player of `base` (a position's player as a team makes him) who also has the
/// advancement skills `extras` (discriminant and value, the team file's order):
/// `make_team_from_file` adds each skill the player does not hold yet to `extra_skills`, then
/// `apply_player_modifiers_from_behaviours` runs the stat increases, and `convert::player_data`
/// reads the values of the whole list.
pub fn with_advancements(base: &Proto, extras: &[(u8, Option<&str>)]) -> Result<Proto, String> {
    use crate::tables::skill_flag as f;
    let mut p = *base;
    let mut skills = SkillSet(p.skills);
    let mut entries: Vec<(u8, Option<&str>)> = base.start.to_vec();
    let pos = base.stats;
    let mut stats = base.stats;
    for &(s, v) in extras {
        let id = ffb_fast::enums::SkillId::from_u8(s);
        if skills.has(id) {
            continue;
        }
        let flags = data25::SKILLS[s as usize].flags;
        if flags & (f::SINGLE_SKULL | f::PASS_BALL_ON) != 0 {
            return Err(format!("advancement skill {id:?} (a Hatred or Animosity value) is not supported"));
        }
        skills.insert(id);
        entries.push((s, v));
        stats = raise_stat(flags >> f::STAT_SHIFT, pos, stats);
    }
    p.skills = skills.0;
    p.stats = stats;
    p.base_agility = stats[2];
    p.base_strength = stats[1];
    p.can_pass = stats[3] != 0;
    use ffb_fast::enums::SkillId as S;
    p.mighty_blow = small(skill_value_int(&entries, S::MightyBlow as u8, 1), "Mighty Blow value")?;
    p.blood_lust = small(skill_value_int(&entries, S::BloodLust as u8, 2), "Blood Lust value")?;
    p.weapon_penalty = small(skill_int_value(&entries, f::SENT_OFF), "secret weapon penalty")?;
    p.loner = small(skill_int_value(&entries, f::LONER), "Loner value")?;
    // (`start` keeps the position's list: the proto is not a position's.)
    Ok(p)
}

/// `convert::raise_of` for a match no team has raised in yet.
pub fn raise_of(teams: [&TeamSpec; 2], slots: &Slots, players: &Table) -> Result<Raise, String> {
    let infected = players.iter().any(|p| p.has_prop(prop::ALLOWS_RAISING_LINEMAN));
    if infected && !data25::PLAGUE_RIDDEN_BLOCK_ONLY {
        return Err("a player that raises infected players in a revision without PLAGUE_RIDDEN_BLOCK_ONLY".into());
    }
    let mut r = Raise::NONE;
    for (t, team) in teams.into_iter().enumerate() {
        let masters = team.has_rule(MASTERS_OF_UNDEATH);
        if !(masters || infected) {
            continue;
        }
        let positions: &[u16] = team.roster_row().map_or(&[], |r| r.raise);
        if positions.len() > RAISE_CANDIDATES || team.players.len() >= TEAM_SLOTS {
            continue;
        }
        let mut cands = [PlayerData::EMPTY; RAISE_CANDIDATES];
        let mut held = true;
        for (i, &p) in positions.iter().enumerate() {
            let proto = &team::position(p).raise;
            if proto.keywords.iter().any(|k| matches!(k, Kw::Custom(_)) && slots.keyword(k).is_none()) {
                held = false;
                break;
            }
            cands[i] = player_data(proto, slots);
        }
        if !held {
            continue;
        }
        r.held[t] = true;
        r.n[t] = positions.len() as u8;
        // `raise_type`: THRALL for a vampire lord without Masters of Undeath.
        r.missing[t] = !masters && team.vampire_lord();
        r.slot[t] = (t * TEAM_SLOTS + team.players.len()) as Slot;
        r.cands[t] = cands;
    }
    Ok(r)
}

/// The table of a match with its raise candidates, made once per content for the life of the
/// process (`convert::shared_table` without a grant), with the grants of its root
/// (`convert::players_of`).
pub fn shared_players(players: &Table, raise: &Raise) -> Result<Players, String> {
    use std::sync::Mutex;
    type Kept = (&'static TableX, Option<&'static ffb_fast::players::Grants>);
    static TABLES: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, g)) = tables.iter().rev().find(|(t, _)| t.t == *players && t.raise == *raise && t.grant.is_none() && t.wisdom.is_none()) {
        return Ok(Players::with_grants(t, *g));
    }
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut |x| &*Box::leak(Box::new(x));
    let t: &'static TableX = if raise.held == [false; 2] {
        Box::leak(Box::new(TableX::plain(*players)))
    } else {
        TableX::build(players, raise, keep).ok_or("raise candidates out of range")?
    };
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut |x| &*Box::leak(Box::new(x));
    let g = build_grants(t, keep).map(|g| &*Box::leak(Box::new(g)));
    tables.push((t, g));
    Ok(Players::with_grants(t, g))
}

fn small_i8(v: i32, what: &str) -> Result<i8, String> {
    i8::try_from(v).map_err(|_| format!("{what} = {v} out of range"))
}

/// `Position::g.options`: the option bits as `convert::position_of` reads each option.
pub fn option_bits(o: &Options) -> u32 {
    let mut bits = 0;
    for (bit, key) in [
        (opt::DIVING_TACKLE_LEAVING_TZ_ONLY, id::DIVING_TACKLE_LEAVING_TZ_ONLY),
        (opt::ENABLE_STALLING_CHECK, id::ENABLE_STALLING_CHECK),
        (opt::STAND_FIRM_NO_DROP_ON_FAILED_DODGE, id::STAND_FIRM_NO_DROP_ON_FAILED_DODGE),
        (opt::ASK_FOR_KICK_AFTER_ROLL, id::ASK_FOR_KICK_AFTER_ROLL),
        (opt::OVERTIME, id::OVERTIME),
        (opt::ENABLE_GETTING_EVEN, id::ENABLE_GETTING_EVEN),
        (opt::END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM, id::END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM),
        (opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION, id::ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION),
        (opt::ARGUE_THE_CALL, id::ARGUE_THE_CALL),
        (opt::ONLY_ONE_BRIBE_PER_SEND_OFF, id::ONLY_ONE_BRIBE_PER_SEND_OFF),
        (opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ, id::GRAB_CANCELS_SIDESTEP_DURING_BLITZ),
        (opt::CLAW_DOES_NOT_STACK, id::CLAW_DOES_NOT_STACK),
        (opt::MB_STACKS_AGAINST_CHAINSAW, id::MB_STACKS_AGAINST_CHAINSAW),
        (opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER, id::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER),
        (opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER, id::BOMBER_PLACED_PRONE_IGNORES_TURNOVER),
        (opt::ALLOW_BRAWLER_ON_BOTH_BLOCKS, id::ALLOW_BRAWLER_ON_BOTH_BLOCKS),
    ] {
        if o.is_option_enabled(key) {
            bits |= bit;
        }
    }
    if o.get(id::OVERTIME_KICK_OFF_RESULTS).unwrap_or("all") == "all" {
        bits |= opt::OVERTIME_KICKOFF_ALL;
    }
    if o.is_enabled("extraMvp") {
        bits |= opt::EXTRA_MVP;
    }
    if o.is_enabled(id::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN) {
        bits |= opt::ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN;
    }
    if o.is_enabled(id::ALLOW_SPECIAL_ACTIONS_FROM_PRONE) {
        bits |= opt::ALLOW_SPECIAL_ACTIONS_FROM_PRONE;
    }
    if o.get("rightStuffCancelsTackle") == Some("true") {
        bits |= opt::RIGHT_STUFF_CANCELS_TACKLE;
    }
    for (bit, key) in [
        (opt::BOMB_BOUNCES_ON_EMPTY_SQUARES, id::BOMB_BOUNCES_ON_EMPTY_SQUARES),
        (opt::CATCH_WORKS_FOR_BOMBS, id::CATCH_WORKS_FOR_BOMBS),
    ] {
        if o.value_with_default(key).as_deref() == Some("true") {
            bits |= bit;
        }
    }
    // (No card is active at the start: `game.is_active(DROPPED_BALL_CAUSES_ARMOUR_ROLL)` is false.)
    if o.is_enabled(id::SPIKED_BALL) {
        bits |= opt::SPIKED_BALL;
    }
    bits
}

/// `convert::pregame` at the start (no petty cash yet, empty inducement sets).
pub fn pregame(home: &TeamSpec, away: &TeamSpec, o: &Options) -> Pregame {
    let mut flags = 0;
    if o.is_option_enabled(id::INDUCEMENTS_ALWAYS_USE_TREASURY) {
        flags |= pg::ALWAYS_USE_TREASURY;
    }
    if o.is_option_enabled(id::INDUCEMENTS_ALLOW_UNDERDOG_SPENDING) {
        flags |= pg::ALLOW_UNDERDOG_SPENDING;
    }
    if home.has_rule(BRIBERY_AND_CORRUPTION) {
        flags |= pg::BRIBERY_AND_CORRUPTION_HOME;
    }
    if away.has_rule(BRIBERY_AND_CORRUPTION) {
        flags |= pg::BRIBERY_AND_CORRUPTION_AWAY;
    }
    if o.get(id::INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG).map(|v| !matches!(v, "false" | "0" | "no")).unwrap_or(true) {
        flags |= pg::PRAYERS_FOR_UNDERDOG;
    }
    let set_cost = o.get_int(id::INDUCEMENT_PRAYERS_COST);
    let prayers_cost = if data25::PRAYER_COST_ZERO_SKIPS && set_cost.is_some_and(|c| c <= 0) {
        0
    } else {
        match set_cost.unwrap_or(50_000) {
            c if c > 0 => c,
            _ => 50_000,
        }
    };
    // `minimum_inducement_cost`.
    let min_cost = |t: &TeamSpec| {
        let ids = if t.has_rule(BRIBERY_AND_CORRUPTION) { data25::MIN_COST_IDS_BRIBERY } else { data25::MIN_COST_IDS };
        ids.iter().map(|i| o.get_int_option(i)).min().unwrap_or(i32::MAX)
    };
    Pregame {
        team_value: [home.team_value, away.team_value],
        treasury: [home.treasury, away.treasury],
        petty_cash_from_tv_diff: [0, 0],
        min_inducement_cost: [min_cost(home), min_cost(away)],
        free_cash: o.get_int_option(id::FREE_INDUCEMENT_CASH),
        prayers_cost,
        flags,
    }
}

/// What the start builds before its sequence runs.
#[derive(Clone)]
pub struct Built {
    pub slots: Slots,
    /// The position of `new_full_pregame` before the start sequence (status STARTING, turn
    /// mode START_GAME, every player a RESERVE in his team's reserve box).
    pub pos: Position,
    /// The sequence's inputs: the teams' dedicated fans, the purchase step's option bits.
    pub dedicated_fans: [i16; 2],
    pub induce: u8,
}

/// The position of a new game of the two teams with these options (P5, P6).
pub fn build(home: &TeamSpec, away: &TeamSpec, o: &Options) -> Result<Built, String> {
    // Each player's proto with his advancements (`make_team_from_file`).
    let mut protos: [Vec<Proto>; 2] = [Vec::new(), Vec::new()];
    for (t, team) in [home, away].into_iter().enumerate() {
        for p in &team.players {
            let mut extras = Vec::with_capacity(p.extra_skills.len());
            for (name, value) in &p.extra_skills {
                let id = team::skill_by_name(name).ok_or_else(|| format!("player {} skill {name:?} does not resolve", p.id))?;
                extras.push((id, value.as_deref()));
            }
            let base = team::team_proto(p.pos);
            protos[t].push(if extras.is_empty() { *base } else { with_advancements(base, &extras).map_err(|e| format!("player {}: {e}", p.id))? });
        }
    }
    let slots = Slots::of(home, away)?;
    let mut pos = Position::blank();
    // `Game::new`: STARTING, START_GAME, half 1, the home team playing, no first offense yet.
    pos.g.status = GameStatus::Starting;
    pos.g.turn_mode = TurnMode::StartGame;
    pos.g.home_first_offense = false;
    pos.g.options = option_bits(o);
    pos.g.max_players_on_field = small_i8(o.get_int_option(id::MAX_PLAYERS_ON_FIELD), "maxPlayersOnField")?;
    pos.g.swoop_distance = small_i8(o.get_int_option(id::SWOOP_DISTANCE), "swoopDistance")?;
    pos.g.max_players_in_wide_zone = small_i8(o.get_int_option(id::MAX_PLAYERS_IN_WIDE_ZONE), "maxPlayersInWideZone")?;
    pos.g.min_players_on_los = small_i8(o.get_int_option(id::MIN_PLAYERS_ON_LOS), "minPlayersOnLos")?;
    pos.g.team_players = [home.players.len() as u8, away.players.len() as u8];
    pos.g.swarming_team = [home, away].map(|t| t.special_rules.iter().any(|r| r.eq_ignore_ascii_case(SWARMING)));
    pos.g.cheerleaders = [small_i8(home.cheerleaders, "cheerleaders")?, small_i8(away.cheerleaders, "cheerleaders")?];
    pos.g.assistant_coaches = [small_i8(home.assistant_coaches, "assistant coaches")?, small_i8(away.assistant_coaches, "assistant coaches")?];
    pos.g.team_rerolls = [small_i8(home.rerolls, "team rerolls")?, small_i8(away.rerolls, "team rerolls")?];
    pos.g.team_apothecaries = [small_i8(home.apothecaries, "team apothecaries")?, small_i8(away.apothecaries, "team apothecaries")?];
    pos.g.mvp_nominations = small_i8(o.get_int_option("mvpNominations"), "mvp nominations")?;
    pos.g.foul_unheld = o.is_enabled(id::FOUL_BONUS)
        || o.is_enabled(id::FOUL_BONUS_OUTSIDE_TACKLEZONE)
        || o.is_enabled("sneakyGitBanToKo")
        || o.get(id::CHAINSAW_TURNOVER).unwrap_or(data25::CHAINSAW_TURNOVER_KICKBACK).eq_ignore_ascii_case(data25::CHAINSAW_TURNOVER_ALL_AV_BREAKS);
    pos.g.chainsaw_turnover = {
        let v = o.get(id::CHAINSAW_TURNOVER).unwrap_or(data25::CHAINSAW_TURNOVER_KICKBACK);
        if v == data25::CHAINSAW_TURNOVER_KICKBACK {
            chainsaw_turnover::KICKBACK
        } else if v.eq_ignore_ascii_case(data25::CHAINSAW_TURNOVER_NEVER) {
            chainsaw_turnover::NEVER
        } else if v.eq_ignore_ascii_case(data25::CHAINSAW_TURNOVER_ALL_AV_BREAKS) {
            chainsaw_turnover::ALL_AV_BREAKS
        } else {
            chainsaw_turnover::OTHER
        }
    };
    pos.g.masters_of_undeath = [home.has_rule(MASTERS_OF_UNDEATH), away.has_rule(MASTERS_OF_UNDEATH)];
    pos.g.named_re_roll = ffb_fast::reroll::named::NONE;
    pos.g.pregame = pregame(home, away, o);
    // The players.
    let mut players: Table = [PlayerData::EMPTY; SLOTS];
    let mut mvp_ineligible = [0u32; 2];
    for (t, team) in [home, away].into_iter().enumerate() {
        for (i, p) in team.players.iter().enumerate() {
            players[t * TEAM_SLOTS + i] = player_data(&protos[t][i], &slots);
            if team::mvp_never(p.pos) {
                mvp_ineligible[t] |= 1 << i;
            }
        }
    }
    pos.g.mvp_ineligible = mvp_ineligible;
    let raise = raise_of([home, away], &slots, &players)?;
    pos.players = shared_players(&players, &raise)?;
    // `UtilBox::box_all_players_at_game_start`: home then away, in list order, each a RESERVE
    // put into the first free row of his team's reserve box.
    let mut board = Board::new(slots.id_rank());
    for (t, team) in [home, away].into_iter().enumerate() {
        let x = if t == 0 { RSV_HOME_X } else { RSV_AWAY_X };
        for i in 0..team.players.len() {
            let s = (t * TEAM_SLOTS + i) as Slot;
            board.set_state(s, PState(RESERVE));
            board.set_coord(s, Coord::new(x, i as i8));
        }
    }
    pos.board = board;
    let dedicated = |v: i32| i16::try_from(v).map_err(|_| format!("dedicated fans = {v} out of range"));
    let induce = buy_inducements_start::init_bits(
        o.is_option_enabled(id::INDUCEMENTS),
        o.is_option_enabled(id::USE_PREDEFINED_INDUCEMENTS),
        o.is_option_enabled(id::INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV),
        o.is_option_enabled(id::INDUCEMENTS_ALLOW_OVERDOG_SPENDING),
    );
    Ok(Built { slots, pos, dedicated_fans: [dedicated(home.dedicated_fans)?, dedicated(away.dedicated_fans)?], induce })
}

/// A started game: the fast core at its first decision.
pub struct Started {
    pub m: Machine<Action>,
    pub ctx: Ctx<SeededDice>,
    /// The match's slots (player ids by slot, custom keywords, raise positions).
    pub slots: Slots,
}

/// `start(home, away, options, seed)`: the game of `GameState::new_full_pregame(home, away,
/// Bb2025, seed, options)` at its first decision, played by the fast core alone. `options` are
/// all the options the game is built with, in order (the parity harness gives
/// `data25::BASELINE_OPTIONS` and then a job's own).
///
/// `Err`: a team or an option the start does not hold, or a start sequence that reaches an
/// unported step before the first decision.
pub fn start(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64) -> Result<Started, String> {
    start_in(home, away, options, seed, &mut Box::new(Fx::new()))
}

/// [`start`] with the caller's effect buffer (the one its game goes on with).
pub fn start_in(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64, fx: &mut Fx) -> Result<Started, String> {
    let o = Options::new(options);
    let b = build(home, away, &o)?;
    let mut m: Machine<Action> = Machine::new();
    if !m.stack.push_sequence(&init_start_game::sequence(b.dedicated_fans, b.induce)) {
        return Err("stack overflow".into());
    }
    let mut ctx = Ctx { pos: b.pos, dice: SeededDice::new(seed), path: Path::EMPTY };
    match m.run::<Bb25<SeededDice>>(&mut ctx, fx) {
        Halt::Decision => Ok(Started { m, ctx, slots: b.slots }),
        other => Err(format!("the start sequence stopped before the first decision: {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new_full_pregame` of the lineman teams: the players boxed home then away in list order
    /// (`util_box.rs` `box_all_players_at_game_start`), the start sequence rolls two d3 and two
    /// d6 and stops at the coin toss with the game ACTIVE.
    #[test]
    fn the_lineman_game_starts_at_the_coin_toss() {
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let o = Options::new(data25::BASELINE_OPTIONS);
        let b = build(&home, &away, &o).unwrap();
        assert_eq!(b.pos.board.coord(0), Coord::new(RSV_HOME_X, 0));
        assert_eq!(b.pos.board.coord(TEAM_SLOTS as Slot + 10), Coord::new(RSV_AWAY_X, 10));
        assert_eq!(b.pos.board.state(5), Some(PState(RESERVE)));
        assert_eq!(b.induce & buy_inducements_start::INIT_NO_INDUCEMENTS, 0);
        let g = start(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        assert_eq!(g.ctx.pos.g.status, GameStatus::Active);
        assert_eq!(g.m.current().map(|e| e.step), Some(ffb_fast::enums::StepId::CoinChoice));
        assert!(g.ctx.dice.calls >= 4);
        assert_eq!(slot_of(&g.slots, "away_03"), TEAM_SLOTS as Slot + 2);
    }

    /// Advancements as `make_team_from_file` adds them: a skill held once, the stat increases
    /// to their caps (AG two better than the position at most), the values read from the
    /// whole list; an unknown name and a Hatred are refused.
    #[test]
    fn advancements_add_skills_and_raise_stats() {
        use ffb_fast::enums::SkillId as S;
        let base = data25::LINEMAN;
        let ag = |n: usize| -> Vec<(u8, Option<&str>)> { vec![(team::skill_by_name("+AG").unwrap(), None); n] };
        // Held once: the second +AG is skipped as the first is held.
        let p = with_advancements(&base, &ag(2)).unwrap();
        assert_eq!(p.stats[2], base.stats[2] - 1);
        assert_eq!(p.base_agility, p.stats[2]);
        let mb = team::skill_by_name("Mighty Blow").unwrap();
        let p = with_advancements(&base, &[(mb, Some("+2")), (team::skill_by_name("Block").unwrap(), None)]).unwrap();
        assert!(SkillSet(p.skills).has(S::Block) && SkillSet(p.skills).has(S::MightyBlow));
        assert_eq!(p.mighty_blow, 2);
        let p = with_advancements(&base, &[(mb, None)]).unwrap();
        assert_eq!(p.mighty_blow, 1);
        let pa = team::skill_by_name("+pa").unwrap();
        let no_pass = Proto { stats: [6, 3, 3, 0, 9], can_pass: false, ..base };
        let p = with_advancements(&no_pass, &[(pa, None)]).unwrap();
        assert_eq!((p.stats[3], p.can_pass), (6, true));
        let hatred = team::skill_by_name("Hatred").unwrap();
        assert!(with_advancements(&base, &[(hatred, Some("Undead"))]).is_err());
        let mut home = TeamSpec::lineman("home", "lineman");
        home.players[0].extra_skills.push(("No Such Skill".into(), None));
        let away = TeamSpec::lineman("away", "lineman");
        assert!(build(&home, &away, &Options::new(&[])).is_err());
        // The two names told apart by case are two skills.
        assert_ne!(team::skill_by_name("SideStep"), team::skill_by_name("Sidestep"));
        assert!(team::skill_by_name("side step").is_some());
    }
}

/// The slot of a player id of the match.
pub fn slot_of(slots: &Slots, id: &str) -> Slot {
    slots.ids.iter().position(|x| !x.is_empty() && x == id).map_or(NO_SLOT, |s| s as Slot)
}
