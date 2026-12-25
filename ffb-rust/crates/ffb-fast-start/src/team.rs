//! A team as the start takes it (P3): what `ffb_parity::harness_api::make_team` builds, as
//! plain data. `ffb-fast-io` reads it from a team file; [`TeamSpec::lineman`] is the synthetic
//! lineman team.

use crate::data25::{POSITIONS, ROSTERS};
use crate::tables::{PositionRow, Proto, RosterRow};

/// What a player is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    /// A position of `data25::POSITIONS`.
    Roster(u16),
    /// The synthetic lineman (`data25::LINEMAN`).
    Lineman,
}

/// One player of a team, in the team's list order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSpec {
    /// The player id (`{side}_{nr:02}` for the parity teams).
    pub id: String,
    pub nr: i32,
    pub pos: Pos,
    /// Advancement skills of a skilled squad (`extra_skills`), as the team file writes them.
    /// Not supported by the start yet: a player with any is refused.
    pub extra_skills: Vec<String>,
}

/// One team: `Team` as the engine holds it, of what the start reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamSpec {
    /// The team id (`{side}_{roster id}`, or `{side}_{name}` for the lineman team).
    pub id: String,
    /// The roster (`data25::ROSTERS`); `None` for the lineman team, whose roster id names no
    /// roster.
    pub roster: Option<u16>,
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

/// A position of a roster by its id (the positions first, then the infamous staff).
pub fn position_by_id(roster: u16, id: &str) -> Option<u16> {
    let r = &ROSTERS[roster as usize];
    (r.first..r.first + r.count).find(|&i| POSITIONS[i as usize].id == id)
}

pub fn position(i: u16) -> &'static PositionRow {
    &POSITIONS[i as usize]
}

/// The player's proto as a team makes him.
pub fn team_proto(p: Pos) -> &'static Proto {
    match p {
        Pos::Roster(i) => &POSITIONS[i as usize].team,
        Pos::Lineman => &crate::data25::LINEMAN,
    }
}
