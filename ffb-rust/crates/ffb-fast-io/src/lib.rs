//! Team files for the standalone start (F12.27, P3): `ffb_parity::harness_api::make_team` as
//! plain reading, with no engine crate.
//!
//! - `lineman`, `teamLinemanParityHome`, `teamLinemanParityAway`: the synthetic lineman team;
//! - otherwise `<teams_dir>/bb2025/team_<name>.json` (`make_team_from_file`): the roster by its
//!   id, each player made from his position (the positions, then the infamous staff), the
//!   players in squad-number order, ids `<side>_<nr:02>`, the team id `<side>_<roster id>`.
//!
//! - a name without a team file: the team drafted from the roster (`make_team_from_roster`);
//! - a hired star (`FFB_HOME_STAR` / `FFB_AWAY_STAR`, `stars::apply_star`) on a team file.
//!
//! A player's advancement skills are read as (name, value); the start resolves them.

use ffb_fast_start::team::{position_by_id, roster_by_id};
use ffb_fast_start::{PlayerSpec, Pos, TeamSpec};
use serde_json::Value;
use std::path::Path;

/// The team of `name` for `side` (`"home"` / `"away"`) from its team file
/// `<dir>/bb2025/team_<name>.json`, the first of `teams_dirs` that has one, with the hired
/// `star` if any; the lineman team for its names. A missing team file, or one that does not
/// read, is an error naming the file (never a stand-in team; for the harness's fallbacks see
/// [`team_or_drafted`]).
pub fn team<P: AsRef<Path>>(name: &str, side: &str, teams_dirs: &[P], star: Option<&str>) -> Result<TeamSpec, String> {
    if matches!(name, "lineman" | "teamLinemanParityHome" | "teamLinemanParityAway") {
        return Ok(TeamSpec::lineman(side, name));
    }
    let file = format!("team_{name}.json");
    let Some(path) = teams_dirs.iter().map(|d| d.as_ref().join("bb2025").join(&file)).find(|p| p.exists()) else {
        let dirs: Vec<String> = teams_dirs.iter().map(|d| d.as_ref().display().to_string()).collect();
        return Err(format!("no team file bb2025/{file} in {dirs:?}"));
    };
    let mut t = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| parse_team(&text, side))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(star) = star {
        t.hire_star(side, name, star)?;
    }
    Ok(t)
}

/// The team as `make_team` builds it, fallbacks included (the differential runs hold the
/// stand-alone start equal to the harness with this): [`team`], but no team file, or one that
/// does not read (any error), gives way to the team drafted from the roster, and a roster not
/// found to the lineman team. A star on a team without a team file is not hired, as in the
/// harness.
pub fn team_or_drafted<P: AsRef<Path>>(name: &str, side: &str, teams_dirs: &[P], star: Option<&str>) -> Result<TeamSpec, String> {
    if matches!(name, "lineman" | "teamLinemanParityHome" | "teamLinemanParityAway") {
        return Ok(TeamSpec::lineman(side, name));
    }
    let file = format!("team_{name}.json");
    let path = teams_dirs.iter().map(|d| d.as_ref().join("bb2025").join(&file)).find(|p| p.exists());
    let file = match path {
        Some(p) => std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|text| parse_team(&text, side)),
        None => Err("no team file".to_string()),
    };
    match file {
        Ok(mut t) => {
            if let Some(star) = star {
                t.hire_star(side, name, star)?;
            }
            Ok(t)
        }
        Err(_) => Ok(TeamSpec::drafted(name, side).unwrap_or_else(|_| TeamSpec::lineman(side, name))),
    }
}

fn int(v: &Value, key: &str, default: Option<i32>) -> Result<i32, String> {
    match v.get(key) {
        Some(x) => x.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("{key} is not a number")),
        None => default.ok_or_else(|| format!("missing field {key}")),
    }
}

/// One `SkillEntry` as (name, value).
fn skill_entry(e: &Value) -> Result<(String, Option<String>), String> {
    match e {
        Value::String(s) => Ok((s.clone(), None)),
        Value::Object(o) => match (o.get("name"), o.get("value")) {
            (Some(Value::String(name)), Some(value)) => {
                let value = match value {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                };
                Ok((name.clone(), Some(value)))
            }
            _ => Err(format!("skill entry {e} is not a SkillEntry")),
        },
        _ => Err(format!("skill entry {e} is not a SkillEntry")),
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
        // The entries (`SkillEntry`, untagged): a name, or {name, value} with the value a
        // string's text or another value's JSON text (`skill_entry_to_skill_with_value`).
        let mut extra_skills = Vec::new();
        if let Some(list) = p.get("skills") {
            for e in list.as_array().ok_or("skills is not a list")? {
                extra_skills.push(skill_entry(e)?);
            }
        }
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
        // `make_team` keeps the found roster of a team file (`team.roster = find_roster(..)`).
        roster_kept: true,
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
            _ => unreachable!(),
        }).id, "human.lineman");
        assert_eq!(t.players[1].extra_skills, [("Block".to_string(), None)]);
        let valued = text.replace(r#"["Block"]"#, r#"[{"name": "Mighty Blow", "value": "+1"}, {"name": "Loner", "value": 4}]"#);
        let t = parse_team(&valued, "away").unwrap();
        assert_eq!(t.players[1].extra_skills, [("Mighty Blow".to_string(), Some("+1".to_string())), ("Loner".to_string(), Some("4".to_string()))]);
        assert!(parse_team(&text.replace(r#"["Block"]"#, r#"[{"name": "Block"}]"#), "home").is_err());
        assert_eq!((t.cheerleaders, t.assistant_coaches, t.rerolls, t.dedicated_fans, t.treasury), (0, 0, 2, 3, 5000));
        assert!(parse_team(&text.replace("human.blitzer", "orc.blitzer"), "home").is_err());
        let none = [Path::new("no such dir")];
        let l = team("lineman", "home", &none, None).unwrap();
        assert_eq!((l.players.len(), l.team_value, l.id.as_str()), (11, 800_000, "home_lineman"));
        // `team_or_drafted`: no team file, the drafted team; no roster either, the lineman team.
        let d = team_or_drafted("human", "home", &none, None).unwrap();
        assert_eq!((d.players.len(), d.rerolls, d.treasury), (11, 3, 0));
        assert!(d.roster.is_some());
        let n = team_or_drafted("no_such_race", "away", &none, None).unwrap();
        assert_eq!(n.id, "away_no_such_race");
        // `team`: no team file is an error, never a stand-in.
        assert!(team("human", "home", &none, None).unwrap_err().contains("no team file"));
    }

    /// `team` reads a team file, and a file that does not read is an error naming it (it used to
    /// give the drafted team without a word); `team_or_drafted` keeps the harness's fallback.
    #[test]
    fn an_unreadable_team_file_is_an_error() {
        let dir = std::env::temp_dir().join("ffb_fast_io_unreadable_team_file_test");
        std::fs::create_dir_all(dir.join("bb2025")).unwrap();
        let good = r#"{"race": "human", "roster_id": "human.lrb6", "rerolls": 3, "apothecaries": 0,
            "dedicated_fans": 3, "treasury": 0, "team_value": 1000000,
            "players": [{"nr": 1, "position_id": "human.ogre"}, {"nr": 2, "position_id": "human.blitzer"}]}"#;
        std::fs::write(dir.join("bb2025/team_good.json"), good).unwrap();
        std::fs::write(dir.join("bb2025/team_bad.json"), good.replace("human.ogre", "orc.ogre")).unwrap();
        let dirs = [dir.as_path()];
        let t = team("good", "home", &dirs, None).unwrap();
        assert_eq!((t.players.len(), t.rerolls, t.apothecaries), (2, 3, 0));
        let e = team("bad", "home", &dirs, None).unwrap_err();
        assert!(e.contains("team_bad.json") && e.contains("orc.ogre"), "{e}");
        let d = team_or_drafted("bad", "home", &dirs, None).unwrap();
        assert_ne!(d.players.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
