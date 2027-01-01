//! The match build and the start (P2, P3, P5, P6, P8): two teams and the options become the
//! fast core's position as `GameState::new_full_pregame` holds the game before the start
//! sequence runs (`Game::new`, the options, `UtilBox::box_all_players_at_game_start`), then the
//! bb2025 start sequence runs on the fast core's own steps to the first decision.
//!
//! Every function names what of the bridge (`ffb-fast-bridge/src/convert.rs`) it builds without
//! the engine; the bridge tests hold the two equal.

use crate::data25::{self, id};
use crate::options::Options;
use crate::tables::{Kw, Proto, Reduce};
use crate::team::{self, Pos, TeamSpec};
use ffb_fast::board::{Board, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use ffb_fast::dice::SeededDice;
use ffb_fast::enums::{GameStatus, TurnMode};
use ffb_fast::geom::{Coord, Path, RSV_AWAY_X, RSV_HOME_X};
use ffb_fast::machine::{Fx, Halt, Machine};
use ffb_fast::players::{
    hire, hire_key, name_key, Hires, Players, Raise, Table, TableX, HIRE_CANDIDATES, RAISE_CANDIDATES, ROOKIE_CANDIDATES,
};
use ffb_fast::props::{prop, PropSet};
use ffb_fast::pstate::{PState, RESERVE};
use ffb_fast::rules::{Action, Bb25, Ctx};
use ffb_fast::state::{chainsaw_turnover, ity, keyword, opt, pg, PlayerData, Position, Pregame, SkillSet};
use ffb_fast::game::Game;
use ffb_fast::steps::{buy_inducements, init_start_game};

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
        // (m37 r14) `SlotMap::of`: and the hire candidates' (the roster's positions with a hire
        // kind), so a star whose custom keyword no player carries is hireable.
        for t in [home, away] {
            if let Some(r) = t.roster_row() {
                for k in r.first..r.first + r.positions {
                    let row = team::position(k);
                    if row.hire_kind == 0 {
                        continue;
                    }
                    for kw in row.hire.keywords {
                        if let Kw::Custom(c) = kw {
                            customs.push(c.to_string());
                        }
                    }
                }
                // (m37 r15) And the raise positions' (`SlotMap::of`, m37 r14), so a raise to a
                // position whose custom keyword no player carries is held (`raise_of`).
                for &i in r.raise {
                    for kw in team::position(i).raise.keywords {
                        if let Kw::Custom(c) = kw {
                            customs.push(c.to_string());
                        }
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
    d.hatred = hatred_bits(proto.hatred, &slots.customs);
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
    d.star = proto.star;
    // The value of his own Working in Tandem (`convert::player_data`).
    let tandem = ffb_fast::enums::SkillId::WorkingInTandem as u8;
    d.tandem = ffb_fast::state::tandem::of(proto.start.iter().find(|(s, _)| *s == tandem).and_then(|(_, v)| *v));
    d
}

/// `PlayerData::hatred` of a player whose skill with `canRerollSingleSkull` has the value
/// `value` (without the temporary ones; "" for none), in a match with the custom keywords
/// `customs` (`SlotMap::customs`): `evaluateHatredAvailability` tests whether the value in lower
/// case holds the defender's keyword in lower case, and a keyword of a position is its
/// official name or its custom key in any case (the bridge refuses one that is not,
/// `convert::player_data`). [`keyword::UNHELD`] for any non-empty value.
pub fn hatred_bits(value: &str, customs: &[String]) -> u64 {
    let v = value.to_lowercase();
    if v.is_empty() {
        return 0;
    }
    let mut bits = keyword::UNHELD;
    for (i, n) in keyword::NAMES.iter().enumerate() {
        if v.contains(&n.to_lowercase()) {
            bits |= 1u64 << i;
        }
    }
    for (j, c) in customs.iter().enumerate().take(keyword::CUSTOMS) {
        if v.contains(c.as_str()) {
            bits |= 1u64 << (keyword::OFFICIAL + j);
        }
    }
    bits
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
        // `player_data` reads the Working in Tandem value from the position's list only.
        if id == ffb_fast::enums::SkillId::WorkingInTandem {
            return Err("advancement skill WorkingInTandem (a value the pass reads) is not supported".into());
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

/// `convert::trainable` (`Hires::trainable_slots`: the length of bb2025
/// `IntensiveTrainingHandler::eligible_skills`, capped at 254) of a player made from `p`: the
/// skills of the ruleset in his normal categories he does not hold whose requirement he meets
/// (StrongArm, Bullseye, LethalFlight, Saboteur) or none of whose conflicting properties his
/// skills have.
pub fn trainable(p: &Proto) -> u8 {
    trainable_count(&SkillSet(p.skills), p.categories)
}

/// (m37 round 10) [`trainable`] of a player with the skills `held` and the normal categories
/// `categories` (`ffb_fast::players::set_trainable_count`: the fast core's Intensive Training
/// count of a player as he is, his temporary skills included).
pub fn trainable_count(held: &SkillSet, categories: u16) -> u8 {
    use crate::tables::NO_CATEGORY;
    if categories == 0 {
        return 0;
    }
    let held = *held;
    let meets = |m: &[u64; 4]| (0..4).any(|k| m[k] & held.0[k] != 0);
    let mut seen = 0usize;
    for (s, row) in data25::SKILLS.iter().enumerate() {
        if row.category == NO_CATEGORY || categories >> row.category & 1 == 0 || held.has(ffb_fast::enums::SkillId::from_u8(s as u8)) {
            continue;
        }
        if if row.needs { meets(&row.need) } else { !meets(&row.conflicts) } {
            seen += 1;
        }
    }
    seen.min(254) as u8
}

/// `convert::raise_of` for a match no team has raised in yet, in its start (with the hires);
/// `protos` the players' protos with their advancements, by team and list order.
pub fn raise_of(teams: [&TeamSpec; 2], protos: &[Vec<Proto>; 2], slots: &Slots, players: &Table, o: &Options) -> Result<Raise, String> {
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
    // The pre-game's view (`players::Hires`): every player's Intensive Training count, kind and
    // name, and (the game is in its start) the hire candidates and the rookies.
    for (t, team) in teams.into_iter().enumerate() {
        let side = if t == 0 { "home" } else { "away" };
        for (i, p) in team.players.iter().enumerate() {
            let s = t * TEAM_SLOTS + i;
            r.hires.trainable_slots[s] = trainable(&protos[t][i]);
            r.hires.categories_slots[s] = protos[t][i].categories;
            // `players::Raise::zap_plain`: nothing temporary on a player in the start.
            r.zap_plain |= 1u64 << s;
            let (kind, name) = match p.pos {
                Pos::Lineman => (0, ""),
                Pos::Roster(k) => (team::position(k).team_kind, team::position(k).name),
                Pos::Star(k) => (data25::STAR_PLAYERS[k as usize].kind, data25::STAR_PLAYERS[k as usize].name),
            };
            if kind != 0 {
                r.hires.kind_slots[s] = kind;
                // The player's name (`make_team_from_file`, `stars::apply_star`).
                r.hires.name_slots[s] = name_key(format!("{side} {name} {}", p.nr).as_bytes());
            }
        }
    }
    hires_of(teams, slots, o, &mut r.hires);
    Ok(r)
}

/// `convert::hires_of`: per team its roster's positions (no infamous staff, as `find_roster`
/// gives them) but IRREGULAR as hire candidates, and the rookie positions.
fn hires_of(teams: [&TeamSpec; 2], slots: &Slots, o: &Options, h: &mut Hires) {
    let thousands = |v: i32| (v >= 0 && v % 1000 == 0 && v / 1000 <= u16::MAX as i32 - 1).then_some((v / 1000) as u16);
    let extra = o.get_int_option(id::INDUCEMENT_MERCENARIES_EXTRA_COST);
    h.merc_skill_cost = thousands(o.get_int_option(id::INDUCEMENT_MERCENARIES_SKILL_COST)).unwrap_or(u16::MAX);
    h.both = [o.is_option_enabled(id::ALLOW_STAR_ON_BOTH_TEAMS), o.is_option_enabled(id::ALLOW_STAFF_ON_BOTH_TEAMS)];
    let custom = |p: &Proto| p.keywords.iter().any(|k| matches!(k, Kw::Custom(_)) && slots.keyword(k).is_none());
    for (t, team) in teams.into_iter().enumerate() {
        let Some(roster) = team.roster_row() else {
            // No roster: no rookie position; no hire.
            h.rookies_held[t] = true;
            continue;
        };
        let positions = roster.first..roster.first + roster.positions;
        let mut n = 0usize;
        let mut held = true;
        for k in positions.clone() {
            let row = team::position(k);
            let kind = row.hire_kind;
            if kind == 0 {
                continue;
            }
            if n >= HIRE_CANDIDATES {
                held = false;
                break;
            }
            let cost = if kind == hire::MERCENARY { row.cost + extra } else { row.cost };
            let Some(cost) = thousands(cost) else {
                held = false;
                break;
            };
            let (key, name) = (hire_key(row.id.as_bytes()), name_key(row.name.as_bytes()));
            if (0..n).any(|i| h.kind[t][i] == kind && (h.key[t][i] == key || (kind != hire::MERCENARY && h.name[t][i] == name))) {
                held = false;
                break;
            }
            h.kind[t][n] = kind;
            h.key[t][n] = key;
            h.name[t][n] = name;
            h.cost[t][n] = cost;
            let ok = !custom(&row.hire);
            h.hireable[t][n] = ok;
            h.trainable[t][n] = row.hire_trainable;
            h.categories[t][n] = row.hire.categories;
            h.data[t][n] = if ok { player_data(&row.hire, slots) } else { PlayerData::EMPTY };
            if kind == hire::MERCENARY && ok {
                h.merc_drop[t][n] = ffb_fast::state::SkillSet(row.hire_merc_drop);
                h.merc_keep[t][n] = ffb_fast::state::SkillSet(row.hire_merc_keep);
            }
            n += 1;
        }
        let mut rookies = 0usize;
        h.rookies_held[t] = true;
        for k in positions {
            let row = team::position(k);
            if !(row.quantity == 12 || row.quantity == 16) || row.hire_kind == 0 {
                continue;
            }
            if rookies < ROOKIE_CANDIDATES && !custom(&row.rookie) {
                h.rookie[t][rookies] = player_data(&row.rookie, slots);
                h.rookie_trainable[t][rookies] = row.rookie_trainable;
                h.rookie_categories[t][rookies] = row.rookie.categories;
                rookies += 1;
            } else {
                h.rookies_held[t] = false;
                break;
            }
        }
        h.rookie_n[t] = if h.rookies_held[t] { rookies as u8 } else { 0 };
        h.held[t] = held;
        h.n[t] = if held { n as u8 } else { 0 };
        if !held {
            h.kind[t] = [0; HIRE_CANDIDATES];
            h.key[t] = [0; HIRE_CANDIDATES];
            h.name[t] = [0; HIRE_CANDIDATES];
            h.cost[t] = [0; HIRE_CANDIDATES];
            h.trainable[t] = [0; HIRE_CANDIDATES];
            h.categories[t] = [ffb_fast::players::CATEGORIES_UNKNOWN; HIRE_CANDIDATES];
            h.data[t] = [PlayerData::EMPTY; HIRE_CANDIDATES];
            h.hireable[t] = [false; HIRE_CANDIDATES];
            h.merc_drop[t] = [ffb_fast::state::SkillSet::EMPTY; HIRE_CANDIDATES];
            h.merc_keep[t] = [ffb_fast::state::SkillSet::EMPTY; HIRE_CANDIDATES];
        }
    }
}

/// The store of every players' table: one table per content (`TableX::same`) for the life of
/// the process, so positions that hold the same players refer to the same table, whichever way
/// they came to it (the table of a match, a remade one, the bridge's conversion), and hash the
/// same. The bridge stores its tables here too.
pub fn keep_table(x: TableX) -> &'static TableX {
    use std::collections::HashMap;
    use std::sync::Mutex;
    // (m37 r18 step 3b) A table gets its frogs here, from its players and candidates
    // (`TableX::fill_frogs`).
    let mut x = x;
    x.fill_frogs();
    static KEPT: Mutex<Option<HashMap<u64, Vec<&'static TableX>>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let bucket = kept.get_or_insert_with(HashMap::new).entry(x.content_hash()).or_default();
    if let Some(t) = bucket.iter().find(|t| t.same(&x)) {
        return *t;
    }
    // (step 4) And its variant forms, once: every player its game can make with a grant.
    keep_variants(&mut x);
    let t: &'static TableX = Box::leak(Box::new(x));
    bucket.push(t);
    t
}

/// (m37 r18 step 4) The table's variant forms (`TableX::each_variant`), sorted and kept for the
/// life of the process with the table (`TableX::set_variants`); none for a table whose game
/// can make no grant.
pub fn keep_variants(x: &mut TableX) {
    let mut v: Vec<(u32, ffb_fast::state::PlayerData)> = Vec::new();
    x.each_variant(&mut |b, c, p| v.push((ffb_fast::players::vkey(b, c, 0), p)));
    if v.is_empty() {
        return;
    }
    v.sort_by_key(|(k, _)| *k);
    let mut forms: Vec<ffb_fast::state::PlayerData> = (0..ffb_fast::players::FORMS).map(|f| *x.form(f)).collect();
    forms.extend(v.iter().map(|e| e.1));
    let key: Vec<u32> = v.iter().map(|(k, _)| *k).collect();
    let ok = x.set_variants(Box::leak(forms.into_boxed_slice()), Box::leak(key.into_boxed_slice()));
    assert!(ok, "the variant forms as the table makes them");
}

/// (m37 r18 step 5) One table's form store ([`append_forms`]): the forms and keys handed out
/// so far, (step 7) and the virtual bases, in blocks that are never freed or written again
/// below their length.
struct Store {
    forms: *mut ffb_fast::state::PlayerData,
    keys: *mut u32,
    /// The forms held (the keys: `len - FORMS`) and the room of the blocks.
    len: usize,
    cap: usize,
    /// (step 7) The virtual bases (`Players`' `vb`: form index | origin << 16), held and room.
    vb: *mut u32,
    vb_len: usize,
    vb_cap: usize,
    /// The bytes of the blocks given up when the store grew (kept: positions may read them).
    old_bytes: usize,
}

impl Store {
    /// The bytes allocated: the live blocks at their room and the blocks given up.
    fn bytes(&self) -> usize {
        use ffb_fast::players::FORMS;
        self.cap * std::mem::size_of::<ffb_fast::state::PlayerData>() + (self.cap - FORMS) * 4 + self.vb_cap * 4 + self.old_bytes
    }

    /// The forms, keys and virtual bases held.
    fn slices(&self) -> (&'static [ffb_fast::state::PlayerData], &'static [u32], &'static [u32]) {
        use ffb_fast::players::FORMS;
        // SAFETY: `len` forms, `len - FORMS` keys and `vb_len` entries are written in the current
        // blocks, which are never freed or written again below those lengths.
        unsafe {
            (
                std::slice::from_raw_parts(self.forms, self.len),
                std::slice::from_raw_parts(self.keys, self.len - FORMS),
                std::slice::from_raw_parts(self.vb, self.vb_len),
            )
        }
    }

    /// Appends form `d` with key `k`. `false`: more forms than a position's u16 index reaches.
    fn push(&mut self, k: u32, d: ffb_fast::state::PlayerData) -> bool {
        use ffb_fast::players::FORMS;
        use ffb_fast::state::PlayerData;
        if self.len + 1 > u16::MAX as usize {
            return false;
        }
        if self.len == self.cap {
            // A new block of twice the room with the forms so far; the old one stays as it is.
            let cap = self.cap * 2;
            let (f, k2, _) = self.slices();
            self.old_bytes += self.cap * std::mem::size_of::<PlayerData>() + (self.cap - FORMS) * 4;
            self.forms = grow(f, cap);
            self.keys = grow(k2, cap - FORMS);
            self.cap = cap;
        }
        // SAFETY: `len < cap`: the slot is in the block's room, past every slice handed out.
        unsafe {
            self.forms.add(self.len).write(d);
            self.keys.add(self.len - FORMS).write(k);
        }
        self.len += 1;
        true
    }
}

/// (m37 r18 step 5) What the form stores hold: the tables with a store, the forms appended past
/// the tables' own, and the bytes allocated (live blocks at their room, and the blocks given up).
pub fn store_stats() -> (usize, usize, usize) {
    let stores = STORES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(m) = stores.as_ref() else { return (0, 0, 0) };
    let (mut forms, mut bytes) = (0, 0);
    for st in m.values() {
        forms += st.len;
        bytes += st.bytes();
    }
    (m.len(), forms, bytes)
}

/// [`store_stats`] of one table's store (the table by `Players::identity`): its forms and bytes
/// (none: `(0, 0)`).
pub fn store_stats_of(table: u64) -> (usize, usize) {
    let stores = STORES.lock().unwrap_or_else(|e| e.into_inner());
    match stores.as_ref().and_then(|m| m.get(&(table as usize))) {
        Some(st) => (st.len, st.bytes()),
        None => (0, 0),
    }
}

// SAFETY: the blocks are reached only under `STORES`' lock to write, and each slice handed out
// covers forms written before it was handed out, never written again.
unsafe impl Send for Store {}

/// The form stores by table (its address).
static STORES: std::sync::Mutex<Option<std::collections::HashMap<usize, Store>>> = std::sync::Mutex::new(None);

/// (m37 r18 step 5) `players::Append`: a table's store of forms, made on the first append from
/// the table's own forms (and variants), each new key appended once. The store grows in blocks:
/// a full block is copied into a new one of twice the room and left as it is (the positions
/// made before read it for ever). Two threads append one after the other (the lock); a key the
/// other thread appended first is found and not appended again. (Step 7) `vbase`: a virtual
/// base of that origin, appended once per origin (the next virtual base's form and entry).
/// `None`: the forms handed in are not a prefix of the store (never: every position's forms come
/// from the table or from here), more forms than a position's u16 form index reaches, or more
/// virtual bases than the key holds.
pub fn append_forms(
    x: &'static TableX,
    fb: &'static [ffb_fast::state::PlayerData],
    vk: &'static [u32],
    vb: &'static [u32],
    new: &[(u32, ffb_fast::state::PlayerData)],
    vbase: Option<(u16, ffb_fast::state::PlayerData)>,
) -> Option<(&'static [ffb_fast::state::PlayerData], &'static [u32], &'static [u32])> {
    use ffb_fast::players::{vkey, FORMS, VBASE, VFROG};
    use ffb_fast::state::PlayerData;
    let mut stores = STORES.lock().unwrap_or_else(|e| e.into_inner());
    let st = stores.get_or_insert_with(std::collections::HashMap::new).entry(x as *const TableX as usize).or_insert_with(|| {
        let (forms, keys): (&[PlayerData], &[u32]) = match x.var() {
            Some(v) => (v.forms(), v.keys()),
            None => (&[], &[]),
        };
        let own: Vec<PlayerData>;
        let f: &[PlayerData] = if forms.is_empty() {
            own = (0..FORMS).map(|i| *x.form(i)).collect();
            &own
        } else {
            forms
        };
        let cap = (f.len() * 2).max(FORMS + 64);
        let vb_cap = 64;
        Store { forms: grow(f, cap), keys: grow(keys, cap - FORMS), len: f.len(), cap, vb: grow::<u32>(&[], vb_cap), vb_len: 0, vb_cap, old_bytes: 0 }
    });
    {
        let (forms, keys, vbs) = st.slices();
        if fb.len() > forms.len() || vk.len() != fb.len() - FORMS || keys[..vk.len()] != *vk || forms[..fb.len()] != *fb {
            return None;
        }
        if vb.len() > vbs.len() || vbs[..vb.len()] != *vb {
            return None;
        }
    }
    if let Some((o, d)) = vbase {
        let held = st.slices().2.iter().any(|e| (*e >> 16) as u16 == o);
        if !held {
            let v = VBASE + st.vb_len;
            if v >= VFROG {
                return None;
            }
            let at = st.len;
            if !st.push(vkey(v, 0, 0), d) {
                return None;
            }
            if st.vb_len == st.vb_cap {
                let cap = st.vb_cap * 2;
                st.old_bytes += st.vb_cap * 4;
                st.vb = grow(st.slices().2, cap);
                st.vb_cap = cap;
            }
            // SAFETY: `vb_len < vb_cap`, past every slice handed out.
            unsafe { st.vb.add(st.vb_len).write(at as u32 | (o as u32) << 16) };
            st.vb_len += 1;
        }
    }
    for (k, d) in new {
        if st.slices().1.contains(k) {
            continue;
        }
        if !st.push(*k, *d) {
            return None;
        }
    }
    Some(st.slices())
}

/// A block of room `cap` with `held` first (leaked, never freed).
fn grow<T: Copy>(held: &[T], cap: usize) -> *mut T {
    let mut v: Vec<T> = Vec::with_capacity(cap.max(held.len()));
    v.extend_from_slice(held);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// The table of a match with its raise candidates, made once per content for the life of the
/// process (`convert::shared_table`), its variant forms with it ([`keep_variants`]).
/// It also sets the fast core's form store ([`append_forms`]: what the pre-game's prayers,
/// hires and rookies append; m37 r18 step 7: a game keeps its table).
pub fn shared_players(players: &Table, raise: &Raise) -> Result<Players, String> {
    use std::sync::Mutex;
    static TABLES: Mutex<Vec<&'static TableX>> = Mutex::new(Vec::new());
    ffb_fast::players::set_trainable_count(trainable_count);
    ffb_fast::players::set_append(append_forms);
    let mut tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = tables.iter().rev().find(|t| t.t == *players && t.raise == *raise) {
        return Ok(Players::shared(t));
    }
    let keep: &mut dyn FnMut(TableX) -> &'static TableX = &mut keep_table;
    // (`convert::shared_table`: a match that raises nobody and holds no hire view keeps the plain
    // table.)
    let t: &'static TableX = if *raise == Raise::NONE {
        keep_table(TableX::plain(*players))
    } else {
        TableX::build(players, raise, keep).ok_or("raise candidates out of range")?
    };
    tables.push(t);
    Ok(Players::shared(t))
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
    match o.get(id::OVERTIME_KICK_OFF_RESULTS).unwrap_or("all") {
        "all" => bits |= opt::OVERTIME_KICKOFF_ALL,
        "randomBlitzOrSolidDefence" => bits |= opt::OVERTIME_KICKOFF_RANDOM,
        "blitz" => bits |= opt::OVERTIME_KICKOFF_BLITZ,
        "solidDefence" => bits |= opt::OVERTIME_KICKOFF_SOLID_DEFENCE,
        _ => {}
    }
    if o.is_enabled(id::OVERTIME_GOLDEN_GOAL) {
        bits |= opt::OVERTIME_GOLDEN_GOAL;
    }
    if o.is_enabled("extraMvp") {
        bits |= opt::EXTRA_MVP;
    }
    if o.is_enabled(id::FOUL_BONUS) {
        bits |= opt::FOUL_BONUS;
    }
    if o.is_enabled(id::FOUL_BONUS_OUTSIDE_TACKLEZONE) {
        bits |= opt::FOUL_BONUS_OUTSIDE_TACKLEZONE;
    }
    if o.is_enabled("sneakyGitBanToKo") {
        bits |= opt::SNEAKY_GIT_BAN_TO_KO;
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
    if data25::PRAYER_BLESSING_OF_NUFFLE && !data25::PRAYER_ROLL_NOT_HARD_CODED {
        flags |= pg::PRAYER_ROLL_8;
    }
    if data25::PRAYER_BLESSING_OF_NUFFLE {
        flags |= pg::BLESSING_OF_NUFFLE;
    }
    // (`pg::ADD_LINEMEN_*`, the Riotous Rookies marks, and the regeneration uses of
    // `TurnData` come from the inducement sets, which are empty at the start.)
    Pregame {
        team_value: [home.team_value, away.team_value],
        treasury: [home.treasury, away.treasury],
        petty_cash_from_tv_diff: [0, 0],
        min_inducement_cost: [min_cost(home), min_cost(away)],
        free_cash: o.get_int_option(id::FREE_INDUCEMENT_CASH),
        prayers_cost,
        flags,
        costs: [inducement_costs(home, o), inducement_costs(away, o)],
    }
}

/// `convert::inducement_costs`: per `ity::NAMES` type what `StepBuyInducements::apply_purchase`
/// charges for one (`get_int_option(getActualCostId(team))`, 0 without a cost option) in
/// thousands, `ity::UNHELD` for a type the collection lacks or a cost that is no whole
/// thousand or does not fit.
pub fn inducement_costs(t: &TeamSpec, o: &Options) -> [u16; ity::N] {
    let bribery = t.has_rule(BRIBERY_AND_CORRUPTION);
    // (`Team.roster`: a drafted team carries none, so no roster takes a reduced cost.)
    let roster_mask = t.roster.filter(|_| t.roster_kept).map_or(0, |r| data25::INDUCEMENT_ROSTER_REDUCED[r as usize]);
    let mut costs = [ity::UNHELD; ity::N];
    for (k, row) in data25::INDUCEMENT_COSTS.iter().enumerate() {
        if !row.held {
            continue;
        }
        let reduced = match row.reduce {
            Reduce::Never => false,
            Reduce::Bribery => bribery,
            Reduce::Roster => roster_mask >> k & 1 == 1,
        };
        let cost = if reduced { row.reduced_cost_id } else { row.cost_id }.map_or(0, |id| o.get_int_option(id));
        if cost >= 0 && cost % 1000 == 0 && cost / 1000 < ity::UNHELD as i32 {
            costs[k] = (cost / 1000) as u16;
        }
    }
    costs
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
    // `game.is_active(FOUL_BREAKS_ARMOUR_WITHOUT_ROLL)`: no card is active at the start. (The
    // foul options are option bits, CHAINSAW_TURNOVER is `chainsaw_turnover`.)
    pos.g.foul_unheld = false;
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
    let raise = raise_of([home, away], &protos, &slots, &players, o)?;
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
    let induce = buy_inducements::init_bits(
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
    let (m, ctx, slots) = start_in_with(home, away, options, SeededDice::new(seed), fx)?;
    Ok(Started { m, ctx, slots })
}

/// (F17.1) [`start_in`] on the caller's dice `dice` (any [`ffb_fast::dice::Dice`]: the bridge's
/// recording dice, which keep every report the start sequence makes): the machine, the context
/// (its dice as the start left them) and the slots at the first decision. With
/// `SeededDice::new(seed)` this is [`start_in`] itself (which calls it): the same position,
/// machine, dice stream and slots.
pub fn start_in_with<D: ffb_fast::dice::Dice>(
    home: &TeamSpec,
    away: &TeamSpec,
    options: &[(&str, &str)],
    dice: D,
    fx: &mut Fx,
) -> Result<(Machine<Action>, Ctx<D>, Slots), String> {
    let o = Options::new(options);
    let b = build(home, away, &o)?;
    // (m37) The single refusal at entry for class (c): rules no bb2025 game fields.
    if let Some(why) = ffb_fast::entry::class_c(&b.pos) {
        return Err(format!("refused at entry (class c): {why}"));
    }
    let mut m: Machine<Action> = Machine::new();
    if !m.stack.push_sequence(&init_start_game::sequence(b.dedicated_fans, b.induce)) {
        return Err("stack overflow".into());
    }
    let mut ctx = Ctx { pos: b.pos, dice, path: Path::EMPTY };
    match m.run::<Bb25<D>>(&mut ctx, fx) {
        Halt::Decision => Ok((m, ctx, b.slots)),
        other => Err(format!("the start sequence stopped before the first decision: {other:?}")),
    }
}

impl Started {
    /// The started game as the search's [`Game`] (`docs/fast/SEARCH_API.md`), at its first
    /// decision, with the match's slots.
    pub fn into_game(self) -> (Game, Slots) {
        (Game::from_ctx(self.m, self.ctx), self.slots)
    }
}

/// [`start`] returning the search's [`Game`] at the first decision (the coin toss of a game
/// without inducements to buy), with the match's slots: start a game, then fork / apply / hash
/// it (`docs/fast/SEARCH_API.md`).
pub fn start_game(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64) -> Result<(Game, Slots), String> {
    start(home, away, options, seed).map(Started::into_game)
}

/// (12-30) [`start_game`] with the purchases as the start's input: `buys[0]` the home team's,
/// `buys[1]` the away team's, each an `act::BUY_INDUCEMENTS` command (`buy_inducements`'
/// path form, `b` 1 for home) or `None` for the empty purchase. Each given purchase is checked
/// first on the pre-game position ([`buy_inducements::buy`], its hires); then every
/// BuyInducements dialog of the start is answered by its team's purchase through the step's own
/// command, which makes Java's checks (the gold among them). The game is at the coin toss.
/// `Err`: a refused purchase, a purchase for a team the start never asks, or a start error.
pub fn start_game_bought(
    home: &TeamSpec,
    away: &TeamSpec,
    options: &[(&str, &str)],
    seed: u64,
    buys: [Option<&Action>; 2],
) -> Result<(Game, Slots), String> {
    use ffb_fast::game::Status;
    use ffb_fast::rules::act;
    let (mut g, slots) = start_game(home, away, options, seed)?;
    for (t, b) in buys.iter().enumerate() {
        if let Some(a) = b {
            if a.kind != act::BUY_INDUCEMENTS || a.b != (t == 0) as i16 {
                return Err(format!("purchase {t}: not a BUY_INDUCEMENTS command of its team"));
            }
            let mut pos = *g.pos();
            if buy_inducements::buy(&mut pos, t, a).is_none() {
                return Err(format!("purchase {t}: a hire refused"));
            }
        }
    }
    let mut asked = [false; 2];
    let mut fx = Box::new(Fx::new());
    loop {
        match g.status() {
            Status::Decision(d) if d.step == ffb_fast::enums::StepId::BuyInducements => {}
            _ => break,
        }
        // The team whose dialog it is: the step's phase (HOME, AWAY).
        let t = match g.machine().current().map(|e| e.p[buy_inducements::PHASE]) {
            Some(buy_inducements::HOME) => 0,
            Some(buy_inducements::AWAY) => 1,
            p => return Err(format!("a purchase dialog in the phase {p:?}")),
        };
        if asked[t] {
            return Err(format!("purchase {t}: asked twice"));
        }
        asked[t] = true;
        let a = match buys[t] {
            Some(a) => *a,
            None => Action::new(act::BUY_NOTHING, 0, 0),
        };
        let before = g.hash();
        g.apply(a, &mut fx);
        if g.hash() == before {
            return Err(format!("purchase {t}: refused by the step"));
        }
    }
    for t in 0..2 {
        if buys[t].is_some() && !asked[t] {
            return Err(format!("purchase {t}: the start asks this team for none"));
        }
    }
    Ok((g, slots))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (m37 r12) `RAISE_CANDIDATES` is the most raise positions of any bb2025 roster (renegades,
    /// 5): every roster's raise is held, and the constant is no larger than it needs to be.
    #[test]
    fn the_raise_candidates_hold_every_roster() {
        let most = data25::ROSTERS.iter().map(|r| r.raise.len()).max().unwrap();
        assert_eq!(most, RAISE_CANDIDATES);
    }

    /// `new_full_pregame` of the lineman teams: the players boxed home then away in list order
    /// (`util_box.rs` `box_all_players_at_game_start`), the start sequence rolls two d3 and two
    /// d6 and stops at the coin toss with the game ACTIVE.
    /// `evaluateHatredAvailability`'s `hated.contains(keyword.to_lowercase())`: a keyword name is
    /// found inside a longer value ("Elf" in "High Elf"), a custom key too, any case; an empty
    /// value hates nothing.
    #[test]
    fn hatred_bits_are_the_keywords_inside_the_value() {
        let customs = ["dark elf".to_string()];
        assert_eq!(hatred_bits("High Elf;DARK ELF", &customs), keyword::UNHELD | 1 << 11 | 1 << keyword::OFFICIAL);
        assert_eq!(hatred_bits("Undead", &customs), keyword::UNHELD | 1 << 36);
        assert_eq!(hatred_bits("troll slayer", &[]), keyword::UNHELD | 1 << 35);
        assert_eq!(hatred_bits("", &customs), 0);
    }

    #[test]
    fn the_lineman_game_starts_at_the_coin_toss() {
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let o = Options::new(data25::BASELINE_OPTIONS);
        let b = build(&home, &away, &o).unwrap();
        assert_eq!(b.pos.board.coord(0), Coord::new(RSV_HOME_X, 0));
        assert_eq!(b.pos.board.coord(TEAM_SLOTS as Slot + 10), Coord::new(RSV_AWAY_X, 10));
        assert_eq!(b.pos.board.state(5), Some(PState(RESERVE)));
        assert_eq!(b.induce & buy_inducements::INIT_NO_INDUCEMENTS, 0);
        let g = start(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        assert_eq!(g.ctx.pos.g.status, GameStatus::Active);
        assert_eq!(g.m.current().map(|e| e.step), Some(ffb_fast::enums::StepId::CoinChoice));
        assert!(g.ctx.dice.calls >= 4);
        assert_eq!(slot_of(&g.slots, "away_03"), TEAM_SLOTS as Slot + 2);
    }

    /// The started game as the search's `Game`: at the coin toss, the decision of the side the
    /// engine names (`home_playing`), the same position and machine
    /// as `start`'s, the same game for the same seed (equal hashes), and it steps: the coin
    /// choice is applied and the game goes on to the next decision.
    #[test]
    fn the_started_game_is_a_search_game() {
        use ffb_fast::game::Status;
        use ffb_fast::rules::act;
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let s = start(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let (g, slots) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        assert_eq!(slots, s.slots);
        assert!(ffb_fast::fastpath::same_position(g.pos(), &s.ctx.pos));
        assert!(ffb_fast::fastpath::same_machine(g.machine(), &s.m));
        let d = g.status().decision().expect("a decision");
        assert_eq!(d.step, ffb_fast::enums::StepId::CoinChoice);
        assert_eq!(d.home, s.ctx.pos.g.home_playing);
        let (g2, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        assert_eq!(g.hash(), g2.hash());
        // Fork and step: the coin choice (heads) moves the fork on, the source stays.
        let mut fx = Box::new(Fx::new());
        let mut f = g.clone();
        let st = f.apply_seeded(Action::new(act::COIN_CHOICE, 1, 0), 11, &mut fx);
        assert!(matches!(st, Status::Decision(_)), "{st:?}");
        assert_ne!(f.hash(), g.hash());
        assert_eq!(g.status().decision().map(|d| d.step), Some(ffb_fast::enums::StepId::CoinChoice));
    }

    /// (12-30) The purchase as the start's input: with 100k free inducement cash and equal team
    /// values both teams are asked (home first, in parallel). A purchase within the gold plays
    /// (the game reaches the coin toss, another game than the empty purchases'); one over the
    /// gold is refused by the step (StepBuyInducements.java:179-183); a purchase of another
    /// team's form, or for a team the start never asks (no free cash), is refused.
    #[test]
    fn the_purchases_are_the_starts_input() {
        use ffb_fast::rules::act;
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let mut opts: Vec<(&str, &str)> = data25::BASELINE_OPTIONS.to_vec();
        opts.push(("freeInducementCash", "100000"));
        let training = |home: bool, n: i8| Action {
            kind: act::BUY_INDUCEMENTS,
            a: 0,
            b: home as i16,
            path: Path::from_slice(&[Coord::new(ity::EXTRA_TEAM_TRAINING as i8, n)]).unwrap(),
        };
        let (none, _) = start_game_bought(&home, &away, &opts, 3, [None, None]).unwrap();
        let one = training(true, 1);
        let (g, _) = start_game_bought(&home, &away, &opts, 3, [Some(&one), None]).unwrap();
        assert_eq!(g.status().decision().map(|d| d.step), Some(ffb_fast::enums::StepId::CoinChoice));
        assert_eq!(none.status().decision().map(|d| d.step), Some(ffb_fast::enums::StepId::CoinChoice));
        assert_ne!(g.hash(), none.hash());
        let two = training(false, 2);
        let err = |r: Result<(Game, Slots), String>| r.err().unwrap_or_default();
        assert!(err(start_game_bought(&home, &away, &opts, 3, [None, Some(&two)])).contains("refused by the step"));
        assert!(err(start_game_bought(&home, &away, &opts, 3, [None, Some(&one)])).contains("of its team"));
        assert!(err(start_game_bought(&home, &away, data25::BASELINE_OPTIONS, 3, [Some(&one), None])).contains("asks this team for none"));
    }

    /// Thread safety (`SEARCH_API.md`, "Guarantees"): `Game` is `Send` and `Sync`; two threads
    /// start and step two games at once (the shared player-table store, `keep_table`, behind its
    /// mutex, is reached by both starts and by every table a step derives) and each plays the
    /// very game it plays alone: the same hashes at every decision, from the legal lists alone
    /// (the code picked by the decision number, the seed the decision number).
    #[test]
    fn two_threads_step_two_games_at_once_as_each_alone() {
        use ffb_fast::game::{Game, Status};
        use ffb_fast::legal::{LegalBuf, Scratch, Status as Listed};
        fn is_send_sync<T: Send + Sync>() {}
        is_send_sync::<Game>();
        fn play(seed: u64, matchup: (&str, &str)) -> Vec<u64> {
            let home = TeamSpec::drafted(matchup.0, "home").unwrap();
            let away = TeamSpec::drafted(matchup.1, "away").unwrap();
            let (mut g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, seed).unwrap();
            let mut fx = Box::new(Fx::new());
            let mut buf = Box::new(LegalBuf::new());
            let mut s = Box::new(Scratch::new());
            let mut out = Vec::new();
            for k in 0..1500u64 {
                if !matches!(g.status(), Status::Decision(_)) {
                    assert!(k > 100, "{:?} at {k}", g.status());
                    break;
                }
                let st = g.legal(&mut buf, &mut s);
                // (The purchase has no list: the empty purchase, as `legal::selfplay` plays it.)
                if st == Listed::Unsupported(ffb_fast::enums::StepId::BuyInducements) {
                    g.apply_seeded(Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0), k, &mut fx);
                    out.push(g.hash());
                    continue;
                }
                if st != Listed::Listed || buf.n == 0 {
                    assert!(k > 100, "{st:?} at {k} {:?}", g.status());
                    break;
                }
                let c = buf.as_slice()[(k as usize * 7 + 3) % buf.n];
                g.apply_code(c, &buf, k, &mut fx);
                out.push(g.hash());
            }
            out
        }
        let a = ("human", "orc");
        let b = ("dwarf", "skaven");
        let alone = (play(5, a), play(9, b));
        assert!(alone.0.len() > 100 && alone.1.len() > 100, "{} {}", alone.0.len(), alone.1.len());
        let ta = std::thread::spawn(move || play(5, a));
        let tb = std::thread::spawn(move || play(9, b));
        let together = (ta.join().unwrap(), tb.join().unwrap());
        assert_eq!(together.0, alone.0);
        assert_eq!(together.1, alone.1);
        // A game moved to another thread mid-play goes on as it would have here.
        let home = TeamSpec::drafted("human", "home").unwrap();
        let away = TeamSpec::drafted("orc", "away").unwrap();
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 5).unwrap();
        let h = g.hash();
        let moved = std::thread::spawn(move || g.hash()).join().unwrap();
        assert_eq!(moved, h);
    }

    /// (m37 r18 step 5) The form store does not grow with the games: games of one match, each
    /// with its own prayers (0 to 3 a game, each the enhancement of `prayer::enhance_all` on its
    /// players, now and then Intensive Training's skill), append each distinct form once; the
    /// same games again append nothing, and new games of the same kind append less and less.
    /// The table itself stays one (no table per prayed game, as before step 5).
    #[test]
    fn the_form_store_does_not_grow_with_the_games() {
        use ffb_fast::players::temp;
        let home = TeamSpec::drafted("dwarf", "home").unwrap();
        let away = TeamSpec::drafted("human", "away").unwrap();
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let base = g.pos().players;
        let table = base.identity();
        let bits = [temp::STAB, temp::AV_UP, temp::MA_DOWN, temp::MIGHTY_BLOW, temp::LONER, temp::PRO];
        let trained = [ffb_fast::enums::SkillId::Block, ffb_fast::enums::SkillId::Dodge, ffb_fast::enums::SkillId::Leap];
        let play = |seeds: std::ops::Range<u64>| {
            for seed in seeds {
                let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
                let mut next = |n: u64| {
                    r ^= r << 13;
                    r ^= r >> 7;
                    r ^= r << 17;
                    r % n
                };
                let mut p = base;
                for _ in 0..next(4) {
                    let team = next(2) as usize;
                    let slot = (team * TEAM_SLOTS) as Slot + next(11) as Slot;
                    let code = if next(8) == 0 { (trained[next(3) as usize] as u16 + 1) << temp::TRAINED_SHIFT } else { bits[next(6) as usize] };
                    let _ = p.add_temp(slot, code);
                }
                assert_eq!(p.identity(), table);
            }
        };
        let mut rows = Vec::new();
        for (k, seeds) in [0..2_000u64, 0..2_000, 2_000..4_000, 4_000..8_000, 8_000..16_000].into_iter().enumerate() {
            play(seeds.clone());
            let (forms, bytes) = store_stats_of(table);
            println!("STORE pass {k} games {seeds:?}: forms {forms} bytes {bytes}");
            rows.push((forms, bytes));
        }
        // The same games again: nothing appended.
        assert_eq!(rows[1], rows[0]);
        // New games append less and less (each distinct form once).
        let grow = |a: usize, b: usize| rows[b].0 - rows[a].0;
        assert!(grow(3, 4) <= grow(0, 2) + grow(2, 3), "{rows:?}");
    }

    /// (m37 r18 step 7) A hire and a rookie are the position's: the slot reads a virtual base of
    /// the table's store, made once per origin (two threads hiring the same read the same keys
    /// and hash), with the candidate's metadata; a removal moves the later players down (each with
    /// his temporaries), the last slot empty; the table stays, and a copy made before keeps its
    /// players and hash.
    #[test]
    fn hires_and_rookies_are_the_positions() {
        use ffb_fast::players::{origin, temp, CATEGORIES_UNKNOWN};
        let home = TeamSpec::drafted("human", "home").unwrap();
        let away = TeamSpec::drafted("orc", "away").unwrap();
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let base = g.pos().players;
        let table = base.identity();
        let h = base.raise().hires;
        let n = g.pos().g.team_players[0] as usize;
        assert!(h.rookies_held[0] && h.rookie_n[0] > 0, "the test needs rookies");
        let c = (0..h.n[0] as usize).find(|c| h.hireable[0][*c]).expect("a hireable candidate");
        let hire_at = move |p: &mut Players| {
            assert!(p.hire(n as Slot, origin::hire(0, c, None)));
            assert!(p.hire(n as Slot + 1, origin::rookie(0, 0)));
            assert!(p.add_temp(n as Slot + 1, temp::STAB));
        };
        let run = move || {
            let mut p = base;
            hire_at(&mut p);
            p
        };
        let (a, b) = (std::thread::spawn(run), std::thread::spawn(run));
        let (a, b) = (a.join().unwrap(), b.join().unwrap());
        let mut ga = g.clone();
        ga.parts_mut().1.pos.players = a;
        let mut gb = g.clone();
        gb.parts_mut().1.pos.players = b;
        assert_eq!(ga.hash(), gb.hash());
        assert_ne!(ga.hash(), g.hash());
        assert_eq!(a.identity(), table);
        for s in 0..SLOTS {
            assert_eq!(a[s], b[s], "{s}");
            assert_eq!(a.key(s), b.key(s), "{s}");
        }
        let hs = n as Slot;
        assert_eq!(a[n], h.data[0][c]);
        assert_eq!(
            (a.categories(hs), a.trainable(hs), a.hire_kind(hs), a.hire_name(hs)),
            (h.categories[0][c], h.trainable[0][c], if h.kind[0][c] == ffb_fast::players::hire::MERCENARY { 0 } else { h.kind[0][c] }, if h.kind[0][c] == ffb_fast::players::hire::MERCENARY { 0 } else { h.name[0][c] })
        );
        assert_eq!((a.categories(hs + 1), a.trainable(hs + 1), a.temps(hs + 1)), (h.rookie_categories[0][0], h.rookie_trainable[0][0], temp::STAB));
        assert!(a.temps_known(hs) && a.temps_known(hs + 1));
        // His zap: the frog of the virtual base, back at the unzap.
        let mut z = a;
        assert!(z.zap(hs + 1));
        assert_eq!(z.temps(hs + 1), temp::STAB);
        z.unzap_all();
        assert_eq!(z[n + 1], a[n + 1]);
        // A removal: the slots after move down with their players and temporaries.
        let mut r = a;
        assert!(r.remove_shift(0, n + 2));
        for s in 0..n + 1 {
            assert_eq!(r[s], a[s + 1], "{s}");
            assert_eq!(r.temps(s as Slot), a.temps(s as Slot + 1), "{s}");
        }
        assert_eq!(r[n + 1], PlayerData::EMPTY);
        assert_eq!(r.categories(n as Slot + 1), CATEGORIES_UNKNOWN);
        assert_eq!(r.categories(n as Slot - 1), h.categories[0][c]);
        // The copy made before.
        assert_eq!(g.pos().players.identity(), table);
        assert_eq!(g.hash(), g.clone().hash());
        for s in 0..SLOTS {
            assert_eq!(g.pos().players[s], base[s]);
        }
    }

    /// (m37 r18) The cost of the state hash on the release layout of the players: a plain game,
    /// one with one prayer's temporary on a player, one with a zapped player (best of many
    /// short batches): `cargo test --release -p ffb-fast-start probe_hash_cost -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore]
    fn probe_hash_cost() {
        use std::hint::black_box;
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let time = |name: &str, g: &ffb_fast::game::Game<ffb_fast::dice::SeededDice>| {
            let (mut best, mut acc) = (f64::MAX, 0u64);
            for _ in 0..400 {
                let t = std::time::Instant::now();
                for _ in 0..5_000 {
                    acc ^= black_box(g).hash();
                }
                best = best.min(t.elapsed().as_nanos() as f64 / 5_000.0);
            }
            black_box(acc);
            println!("HASH {name:8} {best:.1} ns");
        };
        println!(
            "SIZES Position {} Players {}",
            std::mem::size_of::<ffb_fast::state::Position>(),
            std::mem::size_of::<ffb_fast::players::Players>()
        );
        time("plain", &g);
        let mut prayed = g.clone();
        assert!(prayed.parts_mut().1.pos.players.add_temp(3, ffb_fast::players::temp::STAB));
        time("prayer", &prayed);
        let mut zapped = g.clone();
        assert!(zapped.parts_mut().1.pos.players.zap(3));
        time("zap", &zapped);
        // (step 8) How often the hash takes its one-word case (every slot reads his own table
        // player, no zap held) in ordinary drafted games played from the legal lists.
        use ffb_fast::game::Status;
        use ffb_fast::legal::{LegalBuf, Scratch, Status as Listed};
        let mut fx = Box::new(Fx::new());
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        let (mut one, mut all, mut games_any) = (0u64, 0u64, 0u64);
        let races = ["human", "orc", "dwarf", "skaven", "elf", "nurgle", "necromantic", "chaos_dwarf", "amazon", "lizardmen"];
        for (i, pair) in races.windows(2).enumerate() {
            for seed in 0..4u64 {
                let (Ok(home), Ok(away)) = (TeamSpec::drafted(pair[0], "home"), TeamSpec::drafted(pair[1], "away")) else { continue };
                let Ok((mut g, _)) = start_game(&home, &away, data25::BASELINE_OPTIONS, 100 + seed + 10 * i as u64) else { continue };
                let mut any = false;
                for k in 0..4000u64 {
                    if !matches!(g.status(), Status::Decision(_)) {
                        break;
                    }
                    let (_, _, form, zq, _) = g.pos().players.canon();
                    let plain = zq[0] == ffb_fast::board::NO_SLOT && form.iter().enumerate().all(|(s, f)| *f as usize == s);
                    one += plain as u64;
                    all += 1;
                    any |= !plain;
                    let st = g.legal(&mut buf, &mut s);
                    if st == Listed::Unsupported(ffb_fast::enums::StepId::BuyInducements) {
                        g.apply_seeded(Action::new(ffb_fast::rules::act::BUY_NOTHING, 0, 0), k, &mut fx);
                        continue;
                    }
                    if st != Listed::Listed || buf.n == 0 {
                        break;
                    }
                    let c = buf.as_slice()[(k as usize * 7 + 3) % buf.n];
                    g.apply_code(c, &buf, k, &mut fx);
                }
                games_any += any as u64;
            }
        }
        println!("ONE-WORD decisions {one} of {all} ({:.2} %), games with another form at some point {games_any}", 100.0 * one as f64 / all.max(1) as f64);
    }

    /// (m37 r18 step 5) The prayers' temporaries are the position's, their forms appended to the
    /// table's store (`append_forms`): two threads giving the same temporaries to positions of
    /// one table, in opposite orders and with appends of their own between, read the same
    /// players and hash the same; a copy made before an append reads what it read, for ever,
    /// with every form the store moved into a new block since.
    #[test]
    fn two_threads_pray_on_one_table_as_one() {
        use ffb_fast::players::temp;
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let base = g.pos().players;
        let before = g.clone();
        let snapshot: Vec<ffb_fast::state::PlayerData> = (0..SLOTS).map(|s| before.pos().players[s]).collect();
        let order: Vec<(Slot, u16)> = (0..11).map(|s| (s as Slot, temp::STAB)).chain((0..11).map(|s| (TEAM_SLOTS as Slot + s, temp::AV_UP))).collect();
        let run = move |reverse: bool, extra: u16| {
            let mut p = base;
            let mut it: Vec<(Slot, u16)> = order.clone();
            if reverse {
                it.reverse();
            }
            for (k, (s, c)) in it.iter().enumerate() {
                assert!(p.add_temp(*s, *c), "slot {s}");
                // Appends of this thread alone, on a copy (another code, other slots).
                let mut q = p;
                assert!(q.add_temp((k % 11) as Slot, extra) || q.temps((k % 11) as Slot) & extra != 0);
            }
            assert!(!p.add_temp(0, temp::STAB), "a prayer bit twice");
            p
        };
        let run2 = run.clone();
        let ta = std::thread::spawn(move || run(false, temp::PRO));
        let tb = std::thread::spawn(move || run2(true, temp::MIGHTY_BLOW));
        let (a, b) = (ta.join().unwrap(), tb.join().unwrap());
        let (mut ga, mut gb) = (g.clone(), g.clone());
        ga.parts_mut().1.pos.players = a;
        gb.parts_mut().1.pos.players = b;
        assert_eq!(ga.hash(), gb.hash());
        assert_ne!(ga.hash(), g.hash());
        for s in 0..SLOTS {
            assert_eq!(a[s], b[s], "slot {s}");
            assert_eq!(a.key(s), b.key(s));
        }
        assert!(a[0].has_skill(ffb_fast::enums::SkillId::Stab));
        assert_eq!(a[TEAM_SLOTS].stats, {
            let mut st = base[TEAM_SLOTS].stats;
            st[ffb_fast::state::stat::AV] += 1;
            st
        });
        // The copy made before reads what it read, and hashes as before.
        for s in 0..SLOTS {
            assert_eq!(before.pos().players[s], snapshot[s]);
        }
        assert_eq!(before.hash(), g.hash());
        // A zapped player's frog holds his temporaries.
        let mut z = a;
        assert!(z.zap(0));
        assert!(z[0].has_skill(ffb_fast::enums::SkillId::Stab), "the frog keeps his original's temporaries");
        assert_eq!(z.temps(0), temp::STAB);
    }

    /// A zap is the position's (m37 r18 step 3b: the slot's form and a zap entry; the table
    /// holds every player's frog from the start): a fork copies it, a sibling fork keeps its
    /// own. Zapping in one fork changes nothing of the other; while zapped the forks hash apart;
    /// the drive end (`end_turn::unzap_players`, as `StepEndTurn` runs it) puts the original back
    /// in the zapped fork and leaves the other untouched, and the two are then the same game
    /// again.
    #[test]
    fn a_zap_in_one_fork_never_reaches_its_sibling() {
        use ffb_fast::steps::{end_turn::unzap_players, special_effect::zapped};
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let (g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let (mut a, mut b) = (g.clone(), g.clone());
        let frog: Slot = 3;
        let orig = g.pos().players[frog as usize];
        {
            // The ZAP branch's table change (`special_effect::zap_player`).
            let pos = &mut a.parts_mut().1.pos;
            assert_eq!(pos.players.raise().zap_plain >> frog & 1, 1);
            assert!(pos.players.zap(frog));
            pos.g.zapped[0] |= 1 << frog;
        }
        assert_eq!(a.pos().players[frog as usize], zapped(&orig));
        assert_eq!(b.pos().players[frog as usize], orig);
        // (m37 r18 step 3b) The zap is the position's (a form and an entry): the table stays.
        assert_eq!(b.pos().players.identity(), g.pos().players.identity());
        assert_eq!(a.pos().players.identity(), g.pos().players.identity());
        assert_eq!(b.pos().players.zap_held(), 0);
        assert_ne!(a.hash(), b.hash());
        // A fork of the zapped game holds the zap; a fork of the other does not.
        let mut c = b.clone();
        c.copy_from(&a);
        assert_eq!(c.hash(), a.hash());
        assert!(c.pos().players.has_zap_entry(frog));
        // The drive end in both.
        unzap_players(&mut a.parts_mut().1.pos);
        unzap_players(&mut b.parts_mut().1.pos);
        assert_eq!(a.pos().players[frog as usize], orig);
        assert_eq!(a.pos().g.zapped, [0; 2]);
        assert_eq!(b.pos().players.identity(), g.pos().players.identity());
        assert_eq!(b.hash(), g.hash());
        assert_eq!(a.pos().players.identity(), g.pos().players.identity());
        assert_eq!(a.hash(), b.hash());
        // The fork taken while zapped still holds its zap.
        assert_eq!(c.pos().players[frog as usize], zapped(&orig));
    }

    /// A grant made in one fork never reaches its sibling, and grants work in any table: one fork
    /// raises and then grants (Incorporeal's avoid-dodging enhancement in the table the raise led
    /// to), its sibling grants and then raises; neither changes the source or a third fork, both
    /// end at the same table (kept once per content) and hash the same, and taking the grant
    /// away leads back to the table the raise alone made in a fourth fork.
    #[test]
    fn a_grant_in_one_fork_never_reaches_its_sibling_and_works_in_a_raised_table() {
        use ffb_fast::enums::SkillId;
        let home = TeamSpec::lineman("home", "lineman");
        let away = TeamSpec::lineman("away", "lineman");
        let (mut g, _) = start_game(&home, &away, data25::BASELINE_OPTIONS, 3).unwrap();
        let ghost: Slot = 3;
        let free = (0..TEAM_SLOTS).find(|s| g.pos().players[*s] == PlayerData::EMPTY).unwrap() as Slot;
        {
            let pos = &mut g.parts_mut().1.pos;
            let mut t = pos.players.to_table();
            let mut s = *t[ghost as usize].skills();
            s.insert(SkillId::Incorporeal);
            t[ghost as usize].set_skills(s);
            let mut r = *pos.players.raise();
            r.held[0] = true;
            r.n[0] = 1;
            r.slot[0] = free;
            r.cands[0][0] = t[0];
            pos.players = shared_players(&t, &r).unwrap();
        }
        let (mut a, mut b, c, mut d) = (g.clone(), g.clone(), g.clone(), g.clone());
        let src = g.pos().players.identity();
        // Raise, then grant.
        {
            let p = &mut a.parts_mut().1.pos.players;
            assert!(p.add(0, 0));
            assert!(p.grant_tracked(ghost));
        }
        assert_eq!(a.pos().players.grant(), Some(ffb_fast::players::Grant { slot: ghost, skill: SkillId::Incorporeal }));
        assert_eq!(a.pos().players[free as usize], g.pos().players[0]);
        // (m37 r18 step 4) Neither the raise nor the grant makes a table.
        assert_eq!(a.pos().players.identity(), src);
        assert_eq!((b.pos().players.identity(), c.pos().players.identity()), (src, src));
        assert_ne!(a.hash(), b.hash());
        // Grant, then raise: the same table, the same game.
        {
            let p = &mut b.parts_mut().1.pos.players;
            assert!(p.grant_tracked(ghost));
            assert!(p.add(0, 0));
        }
        assert_eq!(a.pos().players.identity(), b.pos().players.identity());
        assert_eq!(a.hash(), b.hash());
        assert_eq!((g.pos().players.identity(), c.pos().players.identity()), (src, src));
        assert_eq!(c.hash(), g.hash());
        // The grant taken away: the table of the raise alone.
        assert!(d.parts_mut().1.pos.players.add(0, 0));
        assert!(a.parts_mut().1.pos.players.ungrant());
        assert_eq!(a.pos().players.identity(), d.pos().players.identity());
        assert_eq!(a.hash(), d.hash());
        // The sibling keeps its grant.
        assert!(b.pos().players.grant().is_some());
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

    /// The proto of `stats` (the position's stats) with the one advancement `skill`, named as
    /// a team file names it.
    fn advanced(stats: [i8; 5], name: &str, skill: ffb_fast::enums::SkillId) -> Proto {
        let s = team::skill_by_name(name).unwrap();
        assert_eq!(s, skill as u8, "{name}");
        let base = Proto { stats, base_agility: stats[2], base_strength: stats[1], can_pass: stats[3] != 0, ..data25::LINEMAN };
        let p = with_advancements(&base, &[(s, None)]).unwrap();
        assert!(SkillSet(p.skills).has(skill));
        p
    }

    /// (m37 ledger) +MA: `player.setMovement(min(min(9, position MA + 2), MA + 1))`; the other
    /// stats stay. engine: movement_increase.rs `name_is_plus_ma`.
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/skillbehaviour/mixed/MovementIncreaseBehaviour.java
    #[test]
    fn movement_increase_adds_one_ma_up_to_nine() {
        use ffb_fast::enums::SkillId;
        assert_eq!(advanced([6, 3, 3, 4, 8], "+MA", SkillId::MovementIncrease).stats, [7, 3, 3, 4, 8]);
        assert_eq!(advanced([8, 3, 3, 4, 8], "+MA", SkillId::MovementIncrease).stats, [9, 3, 3, 4, 8]);
        assert_eq!(advanced([9, 3, 3, 4, 8], "+MA", SkillId::MovementIncrease).stats, [9, 3, 3, 4, 8]);
    }

    /// (m37 ledger) bb2025 +ST: `player.setStrength(min(min(8, position ST + 2), ST + 1))`;
    /// the base strength follows. engine: bb2025/strength_increase.rs `name_is_plus_st`.
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/skillbehaviour/bb2025/StrengthIncreaseBehaviour.java
    #[test]
    fn strength_increase_adds_one_st_up_to_eight() {
        use ffb_fast::enums::SkillId;
        let p = advanced([6, 3, 3, 4, 8], "+ST", SkillId::StrengthIncrease);
        assert_eq!((p.stats, p.base_strength), ([6, 4, 3, 4, 8], 4));
        assert_eq!(advanced([5, 7, 3, 4, 8], "+ST", SkillId::StrengthIncrease).stats, [5, 8, 3, 4, 8]);
        assert_eq!(advanced([5, 8, 3, 4, 8], "+ST", SkillId::StrengthIncrease).stats, [5, 8, 3, 4, 8]);
    }

    /// (m37 ledger) bb2020 / bb2025 +AV: `player.setArmour(min(min(11, position AV + 2),
    /// AV + 1))`. engine: mixed/armour_increase.rs `name_is_plus_av`.
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/skillbehaviour/mixed/ArmourIncreaseBehaviour.java
    #[test]
    fn armour_increase_adds_one_av_up_to_eleven() {
        use ffb_fast::enums::SkillId;
        assert_eq!(advanced([6, 3, 3, 4, 8], "+AV", SkillId::ArmourIncrease).stats, [6, 3, 3, 4, 9]);
        assert_eq!(advanced([6, 3, 3, 4, 10], "+AV", SkillId::ArmourIncrease).stats, [6, 3, 3, 4, 11]);
        assert_eq!(advanced([6, 3, 3, 4, 11], "+AV", SkillId::ArmourIncrease).stats, [6, 3, 3, 4, 11]);
    }

    /// (m37 ledger) bb2025 +PA: no passing (PA 0) becomes 6, else `max(max(1, position PA - 2),
    /// PA - 1)` (lower is better); a player without passing can then pass. engine:
    /// bb2025/passing_increase.rs `name_is_plus_pa`.
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/skillbehaviour/bb2025/PassingIncreaseBehaviour.java
    #[test]
    fn passing_increase_lowers_pa_by_one_down_to_one() {
        use ffb_fast::enums::SkillId;
        assert_eq!(advanced([6, 3, 3, 4, 8], "+PA", SkillId::PassingIncrease).stats, [6, 3, 3, 3, 8]);
        assert_eq!(advanced([6, 3, 3, 2, 8], "+PA", SkillId::PassingIncrease).stats, [6, 3, 3, 1, 8]);
        assert_eq!(advanced([6, 3, 3, 1, 8], "+PA", SkillId::PassingIncrease).stats, [6, 3, 3, 1, 8]);
        let p = advanced([6, 3, 3, 0, 8], "+PA", SkillId::PassingIncrease);
        assert_eq!((p.stats[3], p.can_pass), (6, true));
    }
}

/// The slot of a player id of the match.
pub fn slot_of(slots: &Slots, id: &str) -> Slot {
    slots.ids.iter().position(|x| !x.is_empty() && x == id).map_or(NO_SLOT, |s| s as Slot)
}
