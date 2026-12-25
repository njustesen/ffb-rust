//! Team files for the standalone start (F12.27, P3): `ffb_parity::harness_api::make_team` as
//! plain reading, with no engine crate.
//!
//! - `lineman`, `teamLinemanParityHome`, `teamLinemanParityAway`: the synthetic lineman team;
//! - otherwise `<teams_dir>/bb2025/team_<name>.json` (`make_team_from_file`): the roster by its
//!   id, each player made from his position (the positions, then the infamous staff), the
//!   players in squad-number order, ids `<side>_<nr:02>`, the team id `<side>_<roster id>`.
//!
//! Not supported (an `Err`): a name without a team file (the engine then drafts eleven players
//! from the roster, `make_team_from_roster`), and stars (`FFB_HOME_STAR` / `FFB_AWAY_STAR`).
//! A player's advancement skills are read; the start refuses them.

use ffb_fast_start::team::{position_by_id, roster_by_id};
use ffb_fast_start::{PlayerSpec, Pos, TeamSpec};
use serde_json::Value;
use std::path::Path;

/// The team of `name` for `side` (`"home"` / `"away"`), the team files under `teams_dir` (the
/// directory that holds `bb2025/`).
pub fn team(name: &str, side: &str, teams_dir: &Path) -> Result<TeamSpec, String> {
    if matches!(name, "lineman" | "teamLinemanParityHome" | "teamLinemanParityAway") {
        return Ok(TeamSpec::lineman(side, name));
    }
    let path = teams_dir.join("bb2025").join(format!("team_{name}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_team(&text, side).map_err(|e| format!("{}: {e}", path.display()))
}

fn int(v: &Value, key: &str, default: Option<i32>) -> Result<i32, String> {
    match v.get(key) {
        Some(x) => x.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("{key} is not a number")),
        None => default.ok_or_else(|| format!("missing field {key}")),
    }
}

/// A team file's text (`TeamFileJson`) as the team of `side`.
pub fn parse_team(text: &str, side: &str) -> Result<TeamSpec, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let roster_id = v.get("roster_id").and_then(Value::as_str).ok_or("missing field roster_id")?;
    let roster = roster_by_id(roster_id).ok_or_else(|| format!("roster id '{roster_id}' not found in edition 'bb2025'"))?;
    let mut players = Vec::new();
    for p in v.get("players").and_then(Value::as_array).ok_or("missing field players")? {
        let nr = int(p, "nr", None)?;
        let position_id = p.get("position_id").and_then(Value::as_str).ok_or("missing field position_id")?;
        let pos = position_by_id(roster, position_id)
            .ok_or_else(|| format!("position '{position_id}' not in roster '{roster_id}'"))?;
        // The entries as written (`SkillEntry`); the start refuses a player with any.
        let extra_skills: Vec<String> =
            p.get("skills").and_then(Value::as_array).map(|a| a.iter().map(Value::to_string).collect()).unwrap_or_default();
        players.push(PlayerSpec { id: format!("{side}_{nr:02}"), nr, pos: Pos::Roster(pos), extra_skills });
    }
    // The squad-number order, whatever the file's.
    players.sort_by_key(|p| p.nr);
    let special_rules = match v.get("special_rules") {
        None => Vec::new(),
        Some(a) => a
            .as_array()
            .ok_or("special_rules is not a list")?
            .iter()
            .map(|r| r.as_str().map(str::to_string).ok_or("a special rule that is not a string"))
            .collect::<Result<Vec<_>, _>>()?,
    };
    Ok(TeamSpec {
        id: format!("{side}_{roster_id}"),
        roster: Some(roster),
        players,
        rerolls: int(&v, "rerolls", None)?,
        apothecaries: int(&v, "apothecaries", None)?,
        cheerleaders: int(&v, "cheerleaders", Some(0))?,
        assistant_coaches: int(&v, "assistant_coaches", Some(0))?,
        dedicated_fans: int(&v, "dedicated_fans", None)?,
        team_value: int(&v, "team_value", None)?,
        treasury: int(&v, "treasury", None)?,
        special_rules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `make_team_from_file`: players sorted by number, ids `<side>_<nr:02>`, the team id
    /// `<side>_<roster id>`, sideline staff defaulting to 0, skills kept as written.
    #[test]
    fn a_team_file_reads_as_the_harness_reads_it() {
        let text = r#"{"race": "human", "roster_id": "human.lrb6", "rerolls": 2, "apothecaries": 1,
            "dedicated_fans": 3, "fan_factor": 0, "treasury": 5000, "team_value": 1000000,
            "players": [{"nr": 7, "position_id": "human.blitzer", "skills": ["Block"]},
                        {"nr": 1, "position_id": "human.lineman"}]}"#;
        let t = parse_team(text, "away").unwrap();
        assert_eq!(t.id, "away_human.lrb6");
        assert_eq!(t.players.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["away_01", "away_07"]);
        assert_eq!(ffb_fast_start::team::position(match t.players[0].pos {
            Pos::Roster(i) => i,
            Pos::Lineman => unreachable!(),
        }).id, "human.lineman");
        assert_eq!(t.players[1].extra_skills, ["\"Block\""]);
        assert_eq!((t.cheerleaders, t.assistant_coaches, t.rerolls, t.dedicated_fans, t.treasury), (0, 0, 2, 3, 5000));
        assert!(parse_team(&text.replace("human.blitzer", "orc.blitzer"), "home").is_err());
        let l = team("lineman", "home", Path::new("no such dir")).unwrap();
        assert_eq!((l.players.len(), l.team_value, l.id.as_str()), (11, 800_000, "home_lineman"));
    }
}
