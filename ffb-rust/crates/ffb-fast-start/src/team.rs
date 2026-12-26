//! A team as the start takes it (P3): what `ffb_parity::harness_api::make_team` builds, as
//! plain data. `ffb-fast-io` reads it from a team file; [`TeamSpec::lineman`] is the synthetic
//! lineman team, [`TeamSpec::drafted`] the team the harness drafts from a roster when no team
//! file exists, [`TeamSpec::hire_star`] a hired star (`stars::apply_star`).

use crate::data25::{POSITIONS, ROSTERS, SKILL_EXACT, SKILL_KEYS, SKILL_PLUS, STARS, STAR_PLAYERS};
use crate::tables::{PositionRow, Proto, RosterRow};

/// What a player is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    /// A position of `data25::POSITIONS`.
    Roster(u16),
    /// The synthetic lineman (`data25::LINEMAN`).
    Lineman,
    /// A star's player (`data25::STAR_PLAYERS`).
    Star(u16),
}

/// One player of a team, in the team's list order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSpec {
    /// The player id (`{side}_{nr:02}` for the parity teams).
    pub id: String,
    pub nr: i32,
    pub pos: Pos,
    /// Advancement skills (`extra_skills`) as the team file names them: (name, value), the
    /// value a JSON string's text or another JSON value's text (`skill_entry_to_skill_with_value`).
    pub extra_skills: Vec<(String, Option<String>)>,
}

/// One team: `Team` as the engine holds it, of what the start reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamSpec {
    /// The team id (`{side}_{roster id}`, or `{side}_{name}` for the lineman team).
    pub id: String,
    /// The roster (`data25::ROSTERS`); `None` for the lineman team, whose roster id names no
    /// roster.
    pub roster: Option<u16>,
    /// `Team.roster` is set: `make_team` keeps the found roster of a team file
    /// (`find_roster`); a drafted team (`make_team_from_roster`) and the lineman team carry
    /// none. The inducement types read it (`use_reduced_cost_id`: the Master Chef keyword, the
    /// roster names).
    pub roster_kept: bool,
    pub players: Vec<PlayerSpec>,
    pub rerolls: i32,
    pub apothecaries: i32,
    pub cheerleaders: i32,
    pub assistant_coaches: i32,
    pub dedicated_fans: i32,
    pub team_value: i32,
    pub treasury: i32,
    /// `Team.special_rules`, as given.
    pub special_rules: Vec<String>,
}

impl TeamSpec {
    /// `make_lineman_team(side, name)`: eleven linemen `{side}_01` .. `{side}_11`, 3 re-rolls,
    /// one apothecary, fan factor 5, team value 800,000, no treasury.
    pub fn lineman(side: &str, name: &str) -> TeamSpec {
        let players = (1..=11)
            .map(|nr| PlayerSpec { id: format!("{side}_{nr:02}"), nr, pos: Pos::Lineman, extra_skills: Vec::new() })
            .collect::<Vec<_>>();
        TeamSpec {
            id: format!("{side}_{name}"),
            roster: None,
            roster_kept: false,
            team_value: lineman_team_value(players.len() as i32),
            players,
            rerolls: 3,
            apothecaries: 1,
            cheerleaders: 0,
            assistant_coaches: 0,
            dedicated_fans: 0,
            treasury: 0,
            special_rules: Vec::new(),
        }
    }

    /// `make_team_from_roster(name, side, "bb2025")`: the roster found by name, then up to
    /// eleven players from its non-star positions with a quantity, sorted by (quantity, cost
    /// descending), each position up to its quantity; 3 re-rolls, an apothecary when the roster
    /// has one, the roster's special rules, the drafted players' costs as the team value.
    pub fn drafted(name: &str, side: &str) -> Result<TeamSpec, String> {
        let r = roster_by_name(name).ok_or_else(|| format!("roster '{name}' not found in edition 'bb2025'"))?;
        let row = &ROSTERS[r as usize];
        let mut non_star: Vec<u16> = (row.first..row.first + row.positions)
            .filter(|&i| {
                let p = &POSITIONS[i as usize];
                p.json_type != "Star" && p.json_type != "Infamous Staff" && p.quantity > 0
            })
            .collect();
        // A stable sort, as `sort_by_key`.
        non_star.sort_by_key(|&i| (POSITIONS[i as usize].quantity, -POSITIONS[i as usize].cost));
        let mut players = Vec::new();
        'outer: for &i in &non_star {
            let max_this = POSITIONS[i as usize].quantity.min(11 - players.len() as i32);
            for _ in 0..max_this {
                if players.len() >= 11 {
                    break 'outer;
                }
                let nr = players.len() as i32 + 1;
                players.push(PlayerSpec { id: format!("{side}_{nr:02}"), nr, pos: Pos::Roster(i), extra_skills: Vec::new() });
            }
        }
        if players.is_empty() {
            return Err(format!("roster '{name}' has no non-star positions"));
        }
        // The engine pairs the players with the positions' costs repeated by quantity.
        let costs = non_star.iter().flat_map(|&i| std::iter::repeat(POSITIONS[i as usize].cost).take(POSITIONS[i as usize].quantity as usize));
        let team_value = players.iter().zip(costs).map(|(_, c)| c).sum();
        Ok(TeamSpec {
            id: format!("{side}_{}", row.id),
            roster: Some(r),
            roster_kept: false,
            players,
            rerolls: 3,
            apothecaries: row.apothecary as i32,
            cheerleaders: 0,
            assistant_coaches: 0,
            dedicated_fans: 0,
            team_value,
            treasury: 0,
            special_rules: row.special_rules.iter().map(|s| s.to_string()).collect(),
        })
    }

    /// `stars::apply_star(team, side, "bb2025", squad, star)`: the star's players take the next
    /// shirts after the squad's, the team value grows by their costs, the players are sorted by
    /// number. `squad` is the squad's name (a `_sk` / `_st` squad hires as its base squad).
    pub fn hire_star(&mut self, side: &str, squad: &str, star: &str) -> Result<(), String> {
        let s = STARS.iter().find(|s| s.id == star).ok_or_else(|| format!("bb2025: unknown star '{star}'"))?;
        let hiring = squad.strip_suffix("_sk").or_else(|| squad.strip_suffix("_st")).unwrap_or(squad);
        if !s.eligible.contains(&hiring) {
            return Err(format!("bb2025: star '{star}' is not hireable by '{squad}'"));
        }
        let max = self.players.iter().map(|p| p.nr).max().unwrap_or(0);
        for (k, i) in (s.first..s.first + s.count).enumerate() {
            let nr = max + 1 + k as i32;
            self.team_value += STAR_PLAYERS[i as usize].cost;
            self.players.push(PlayerSpec { id: format!("{side}_{nr:02}"), nr, pos: Pos::Star(i), extra_skills: Vec::new() });
        }
        self.players.sort_by_key(|p| p.nr);
        Ok(())
    }

    pub fn roster_row(&self) -> Option<&'static RosterRow> {
        self.roster.map(|r| &ROSTERS[r as usize])
    }

    /// `Team.vampire_lord` (the roster's keyword).
    pub fn vampire_lord(&self) -> bool {
        self.roster_row().is_some_and(|r| r.vampire_lord)
    }

    /// The team has the special rule of that name (`==`, as `Team.special_rules` is compared).
    pub fn has_rule(&self, name: &str) -> bool {
        self.special_rules.iter().any(|r| r == name)
    }
}

/// `lineman_team_value`: 3 re-rolls at 50,000, fan factor 5, one apothecary, linemen at 50,000.
pub fn lineman_team_value(players: i32) -> i32 {
    3 * 50_000 + 5 * 10_000 + 50_000 + players * 50_000
}

/// The roster of that id.
pub fn roster_by_id(id: &str) -> Option<u16> {
    ROSTERS.iter().position(|r| r.id == id).map(|i| i as u16)
}

/// `make_team_from_roster`'s lookup: the aliases, then the first roster whose name or id
/// matches after normalising (alphanumerics, lower case), or whose id starts with `name.`, or
/// whose normalised id starts with the normalised name.
pub fn roster_by_name(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    let name = match lower.as_str() {
        "renegades" => "chaos renegade",
        "chaos_chosen" => "chaos",
        "dark_elf_league_fumbbl" => "4959",
        "khemri_fumbbl" => "55051",
        "slann_fumbbl" => "744258",
        _ => name,
    };
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let n = norm(name);
    let prefix = format!("{}.", name.to_ascii_lowercase());
    ROSTERS
        .iter()
        .position(|r| norm(r.name) == n || norm(r.id) == n || r.id.to_ascii_lowercase().starts_with(&prefix) || norm(r.id).starts_with(&n))
        .map(|i| i as u16)
}

/// A position of a roster by its id (the positions first, then the infamous staff).
pub fn position_by_id(roster: u16, id: &str) -> Option<u16> {
    let r = &ROSTERS[roster as usize];
    (r.first..r.first + r.count).find(|&i| POSITIONS[i as usize].id == id)
}

pub fn position(i: u16) -> &'static PositionRow {
    &POSITIONS[i as usize]
}

/// The player's proto as a team makes him (before his advancements).
pub fn team_proto(p: Pos) -> &'static Proto {
    match p {
        Pos::Roster(i) => &POSITIONS[i as usize].team,
        Pos::Lineman => &crate::data25::LINEMAN,
        Pos::Star(i) => &STAR_PLAYERS[i as usize].proto,
    }
}

/// Never an MVP: a Star, Mercenary or Infamous Staff player.
pub fn mvp_never(p: Pos) -> bool {
    match p {
        Pos::Roster(i) => POSITIONS[i as usize].mvp_never,
        Pos::Lineman => false,
        Pos::Star(i) => STAR_PLAYERS[i as usize].mvp_never,
    }
}

/// `SkillId::from_class_name`: the skill's discriminant.
pub fn skill_by_name(s: &str) -> Option<u8> {
    if let Some((_, id)) = SKILL_EXACT.iter().find(|(n, _)| *n == s) {
        return Some(*id);
    }
    let upper = s.to_ascii_uppercase();
    if let Some((_, id)) = SKILL_PLUS.iter().find(|(n, _)| *n == upper) {
        return Some(*id);
    }
    let n: String = s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    SKILL_KEYS.binary_search_by(|(k, _)| (*k).cmp(n.as_str())).ok().map(|i| SKILL_KEYS[i].1)
}
