//! F17.2 W1: `MatchStatic`, the static table of a match (`docs/fast/F17_2_MODEL_VIEW.md` 1.2,
//! 1.4.2, 1.4.8, 2.2, 6.1 W1).
//!
//! What the fast core's `Position` never needs and the model view does: the two `ffb_model`
//! `Team`s as fielded, a `Player` for every player the players' table can hold (the fielded
//! players and the raise, hire and rookie candidates), the full `GameOptions`, the rules, the
//! server revision, the defect fixes, and the slot map (player ids by slot, the custom
//! keywords with their roster spelling, the raise position ids). Host side only: nothing of the
//! fast core reads it, and this module is in neither cache key (`host/mod.rs`).
//!
//! Two constructors: [`MatchStatic::from_game`] from an engine `Game` (the bridge's entry path),
//! and [`MatchStatic::from_teams`] from caller-given `Team`s and options (the fast start path:
//! the host loads full teams as the engine and the server do, decision 4; `TeamSpec` stays).
//!
//! The candidates are templates: the engine makes a raised, hired or rookie player with
//! `Player::from_position` at the moment he joins, with an id, a name and a shirt number that
//! depend on the game (`<team>S<n>`, the dead player's name, the team's highest nr + 1). The
//! template is that same call with placeholder id, name and nr 0; the view (W3) sets the three.
//!
//! The codec ([`MatchStatic::to_json`], [`MatchStatic::from_json`]) writes each team twice: the
//! Java-faithful `Team::to_json_value_with` (the form a save and a client read, with its roster
//! when the engine keeps one) and the team's own serde form, which is what is decoded. The Java
//! JSON alone does not give the engine's `Team` back: it has no field for the engine's position
//! caches (`position_cost`, `keywords`, `skill_categories_normal`, the position stats), the
//! starting / extra skill split, the inducement counts (`bribes`, `master_chefs`, ...), the
//! roster id of a team without a roster, `vampire_lord` and `necromancer` (test
//! `the_java_team_json_alone_loses_engine_fields`). On decode the Java JSON of the decoded team
//! must equal the stored one (a self-check). Options are the Java `GameOptions` JSON (lossless);
//! the revision and the defect fixes their serde form (Java has no JSON for them).

use crate::convert::SlotMap;
use ffb_model::enums::{PlayerType, Rules};
use ffb_model::model::game::Game;
use ffb_model::model::game_options::GameOptions;
use ffb_model::model::java_defect_fixes::JavaDefectFixes;
use ffb_model::model::player::Player;
use ffb_model::model::server_revision::ServerRevision;
use ffb_model::model::team::Team;
use serde_json::{json, Value};

/// The codec's version: bump when the JSON's shape or meaning changes.
pub const MATCH_STATIC_VERSION: u32 = 1;

/// One candidate of the players' table: the roster position it is made from and the engine's
/// `Player` for it (template: placeholder id, name, nr).
#[derive(Clone, Debug)]
pub struct Candidate {
    pub position_id: String,
    pub position_name: String,
    pub player: Player,
}

/// The candidates of one team, in the engine's orders.
#[derive(Clone, Debug, Default)]
pub struct Candidates {
    /// `InjuryMechanic::raise_positions` (bb2025): the order of `Raise::cands` and
    /// `SlotMap::raise`.
    pub raise: Vec<Candidate>,
    /// The roster's positions but IRREGULAR, in roster order (`convert::hires_of`, `Hires`):
    /// stars and infamous staff as `from_position`, the others as mercenaries (type
    /// `Mercenary`, Loner added).
    pub hire: Vec<Candidate>,
    /// The rookie positions (quantity 12 or 16, not IRREGULAR), as
    /// `StepRiotousRookies::riotous_player` makes them (type `RiotousRookie`, Loner,
    /// JOURNEYMAN).
    pub rookie: Vec<Candidate>,
}

#[derive(Clone, Debug)]
pub struct MatchStatic {
    /// The teams as fielded; a zapped player stands as his original (`Game::zapped_players`).
    pub home: Team,
    pub away: Team,
    /// Per team (home, away).
    pub candidates: [Candidates; 2],
    pub options: GameOptions,
    pub rules: Rules,
    pub server_revision: ServerRevision,
    pub defect_fixes: JavaDefectFixes,
    /// Player ids by slot, team ids, custom keyword keys, raise position ids.
    pub slots: SlotMap,
    /// Per custom keyword key of `slots.customs` (same order): the spelling the roster gives it
    /// (`Keyword::get_name` of the custom keyword, what `gettingEvenRoll` writes).
    pub custom_spellings: Vec<String>,
}

/// `Keyword::for_name_at` of a player's keyword text at a revision: the custom keyword's
/// (key, spelling), or `None` for an official one.
fn custom_of(name: &str, revision: ServerRevision) -> Option<(String, String)> {
    match ffb_model::enums::Keyword::for_name_at(name, revision) {
        ffb_model::enums::Keyword::CUSTOM(c) => Some((c.key().to_string(), c.name().to_string())),
        _ => None,
    }
}

/// The roster the engine reads for a team (`util_inducement_catalog::roster_of`).
fn roster_of(game: &Game, team: &Team) -> Option<ffb_model::model::roster::Roster> {
    ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team)
}

fn candidates_of(game: &Game, home: bool) -> Candidates {
    use ffb_model::model::roster_position::RosterPosition;
    let team = if home { &game.team_home } else { &game.team_away };
    let cand = |pos: &RosterPosition, id: &str, name: &str| Candidate {
        position_id: pos.id.clone(),
        position_name: pos.name.clone(),
        player: Player::from_position(id.to_string(), name.to_string(), 0, pos),
    };
    let mut c = Candidates::default();
    for pos in crate::convert::raise_positions(game, home) {
        c.raise.push(cand(&pos, "raise candidate", "raise candidate"));
    }
    if let Some(roster) = roster_of(game, team) {
        for pos in roster.positions.iter().filter(|p| p.player_type != PlayerType::Irregular) {
            let mut k = cand(pos, "hire candidate", &pos.name);
            if !matches!(pos.player_type, PlayerType::Star | PlayerType::InfamousStaff) {
                k.player.player_type = PlayerType::Mercenary;
                k.player.add_skill(ffb_model::enums::SkillId::Loner);
            }
            c.hire.push(k);
        }
        for pos in roster.positions.iter().filter(|p| (p.quantity == 12 || p.quantity == 16) && p.player_type != PlayerType::Irregular) {
            let mut k = cand(pos, "rookie", "rookie");
            k.player.player_type = PlayerType::RiotousRookie;
            k.player.add_skill(ffb_model::enums::SkillId::Loner);
            k.player.player_status = ffb_model::model::player_status::PlayerStatus::JOURNEYMAN;
            c.rookie.push(k);
        }
    }
    c
}

impl MatchStatic {
    /// From an engine `Game` (the bridge's entry path: the game at the decision the fast engine
    /// enters). A zapped player is kept as his original.
    pub fn from_game(game: &Game) -> Result<MatchStatic, String> {
        let slots = SlotMap::of(game)?;
        let unzap = |t: &Team| {
            let mut t = t.clone();
            for p in &mut t.players {
                if let Some(z) = game.zapped_players.iter().find(|z| z.original_player.id == p.id) {
                    *p = z.original_player.clone();
                }
            }
            t
        };
        let candidates = [candidates_of(game, true), candidates_of(game, false)];
        // The spelling of each custom key: from the players, then the candidates (the keys of
        // `SlotMap::of` come from the same places).
        let mut spelled: Vec<(String, String)> = Vec::new();
        let players = game.team_home.players.iter().chain(game.team_away.players.iter());
        let cands = candidates.iter().flat_map(|c| c.raise.iter().chain(c.hire.iter()).chain(c.rookie.iter())).map(|c| &c.player);
        for p in players.chain(cands) {
            for k in &p.keywords {
                if let Some((key, name)) = custom_of(k, game.server_revision) {
                    if !spelled.iter().any(|(k2, _)| *k2 == key) {
                        spelled.push((key, name));
                    }
                }
            }
        }
        let custom_spellings = slots
            .customs
            .iter()
            .map(|key| spelled.iter().find(|(k, _)| k == key).map(|(_, n)| n.clone()).ok_or_else(|| format!("custom keyword {key}: no spelling")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MatchStatic {
            home: unzap(&game.team_home),
            away: unzap(&game.team_away),
            candidates,
            options: game.options.clone(),
            rules: game.rules,
            server_revision: game.server_revision,
            defect_fixes: game.defect_fixes,
            slots,
            custom_spellings,
        })
    }

    /// From caller-given teams and options (the fast start path): the teams as the engine loads
    /// them (`jobs::side_team`, the server's join), the options as `new_full_pregame` sets them.
    /// The revision and the defect fixes are `Game::new`'s; set the fields afterwards for others.
    pub fn from_teams(home: Team, away: Team, options: &[(&str, &str)], rules: Rules) -> Result<MatchStatic, String> {
        let mut game = Game::new(home, away, rules);
        for (k, v) in options {
            game.options.set(*k, *v);
        }
        MatchStatic::from_game(&game)
    }

    fn team(&self, home: bool) -> &Team {
        if home {
            &self.home
        } else {
            &self.away
        }
    }

    // --- The seven report model-view needs (`reports::MODEL_VIEW_NEEDS`) ---

    /// `coachName`: `Team::coach` (`coinThrow` names the choosing team's coach).
    pub fn coach_name(&self, home: bool) -> &str {
        &self.team(home).coach
    }

    /// `teamName`: `Team::name` (`prayerRoll`).
    pub fn team_name(&self, home: bool) -> &str {
        &self.team(home).name
    }

    /// `dedicatedFans`: `Team::dedicated_fans`, which `StepDedicatedFans::modifier` compares the
    /// roll with.
    pub fn dedicated_fans(&self, home: bool) -> i32 {
        self.team(home).dedicated_fans
    }

    /// `raisePositionName`: the name of the team's raise position `index` (`Raise::cands`,
    /// `Action::PositionSelection`), as `raiseDead` writes it.
    pub fn raise_position_name(&self, home: bool, index: usize) -> Option<&str> {
        self.candidates[!home as usize].raise.get(index).map(|c| c.position_name.as_str())
    }

    /// `hireName`: the name of the team's hire candidate `index` (`Hires`' order), as
    /// `doubleHiredStarPlayer` / `doubleHiredStaff` write it.
    pub fn hire_name(&self, home: bool, index: usize) -> Option<&str> {
        self.candidates[!home as usize].hire.get(index).map(|c| c.position_name.as_str())
    }

    /// `hireName` by the position id (`Hires::key` is a hash of it).
    pub fn hire_name_of(&self, home: bool, position_id: &str) -> Option<&str> {
        self.candidates[!home as usize].hire.iter().find(|c| c.position_id == position_id).map(|c| c.position_name.as_str())
    }

    /// `customKeywordSpelling`: the roster's spelling of a custom keyword held by its key
    /// (`SlotMap::customs`: trimmed, lower case).
    pub fn custom_keyword_spelling(&self, key: &str) -> Option<&str> {
        self.slots.customs.iter().position(|k| k == key).map(|i| self.custom_spellings[i].as_str())
    }

    /// `customKeywordSpelling` by the fast core's keyword index (`keyword::OFFICIAL` + place).
    pub fn custom_keyword_spelling_at(&self, keyword: u8) -> Option<&str> {
        (keyword as usize).checked_sub(ffb_fast::state::keyword::OFFICIAL).and_then(|i| self.custom_spellings.get(i)).map(|s| s.as_str())
    }

    /// `unzapPlayers`: the fielded `Player` of an id (the original of a zapped player). What
    /// the player gained in the game (used skills while zapped) is not static: the view adds it
    /// (W3).
    pub fn fielded_player(&self, id: &str) -> Option<&Player> {
        self.home.player(id).or_else(|| self.away.player(id))
    }

    /// `unzapPlayers` as `turnEnd` writes it: the player's Java JSON.
    pub fn unzap_player_json(&self, id: &str) -> Result<Value, String> {
        self.fielded_player(id).ok_or_else(|| format!("no player {id}"))?.to_json_value(self.rules)
    }

    // --- The codec ---

    /// The JSON of the table (see the module text).
    pub fn to_json(&self) -> Result<Value, String> {
        let team = |t: &Team| -> Result<Value, String> {
            Ok(json!({
                "faithful": t.to_json_value(self.rules)?,
                "engine": serde_json::to_value(t).map_err(|e| e.to_string())?,
            }))
        };
        let cands = |c: &[Candidate]| -> Result<Value, String> {
            c.iter()
                .map(|c| {
                    Ok(json!({
                        "positionId": c.position_id,
                        "positionName": c.position_name,
                        "faithful": c.player.to_json_value(self.rules)?,
                        "engine": serde_json::to_value(&c.player).map_err(|e| e.to_string())?,
                    }))
                })
                .collect::<Result<Vec<_>, String>>()
                .map(Value::Array)
        };
        let side = |c: &Candidates| -> Result<Value, String> {
            Ok(json!({ "raise": cands(&c.raise)?, "hire": cands(&c.hire)?, "rookie": cands(&c.rookie)? }))
        };
        Ok(json!({
            "matchStaticVersion": MATCH_STATIC_VERSION,
            "rules": self.rules.name(),
            "serverRevision": serde_json::to_value(self.server_revision).map_err(|e| e.to_string())?,
            "defectFixes": serde_json::to_value(self.defect_fixes).map_err(|e| e.to_string())?,
            "gameOptions": self.options.to_json_value(),
            "teamHome": team(&self.home)?,
            "teamAway": team(&self.away)?,
            "candidatesHome": side(&self.candidates[0])?,
            "candidatesAway": side(&self.candidates[1])?,
            "slotMap": {
                "ids": self.slots.ids,
                "teams": self.slots.teams,
                "customs": self.slots.customs,
                "raise": self.slots.raise,
            },
            "customSpellings": self.custom_spellings,
        }))
    }

    /// The table from [`MatchStatic::to_json`]; `Err` on another version, a missing part, or a
    /// decoded team or player whose Java JSON is not the stored one.
    pub fn from_json(v: &Value) -> Result<MatchStatic, String> {
        let version = v["matchStaticVersion"].as_u64().ok_or("matchStaticVersion missing")?;
        if version != MATCH_STATIC_VERSION as u64 {
            return Err(format!("matchStaticVersion {version}, this build reads {MATCH_STATIC_VERSION}"));
        }
        let rules = match v["rules"].as_str() {
            Some(r) if r == Rules::Bb2016.name() => Rules::Bb2016,
            Some(r) if r == Rules::Bb2020.name() => Rules::Bb2020,
            Some(r) if r == Rules::Bb2025.name() => Rules::Bb2025,
            Some(r) if r == Rules::Common.name() => Rules::Common,
            other => return Err(format!("rules {other:?}")),
        };
        let de = |x: &Value, what: &str| -> Result<Value, String> {
            if x.is_null() {
                Err(format!("{what} missing"))
            } else {
                Ok(x.clone())
            }
        };
        let server_revision: ServerRevision = serde_json::from_value(de(&v["serverRevision"], "serverRevision")?).map_err(|e| e.to_string())?;
        let defect_fixes: JavaDefectFixes = serde_json::from_value(de(&v["defectFixes"], "defectFixes")?).map_err(|e| e.to_string())?;
        let mut options = GameOptions::new();
        options.init_from(&v["gameOptions"])?;
        let team = |x: &Value, what: &str| -> Result<Team, String> {
            let t: Team = serde_json::from_value(de(&x["engine"], what)?).map_err(|e| format!("{what}: {e}"))?;
            if t.to_json_value(rules)? != x["faithful"] {
                return Err(format!("{what}: the decoded team's Java JSON is not the stored one"));
            }
            Ok(t)
        };
        let cands = |x: &Value, what: &str| -> Result<Vec<Candidate>, String> {
            x.as_array()
                .ok_or_else(|| format!("{what} missing"))?
                .iter()
                .map(|c| {
                    let player: Player = serde_json::from_value(de(&c["engine"], what)?).map_err(|e| format!("{what}: {e}"))?;
                    if player.to_json_value(rules)? != c["faithful"] {
                        return Err(format!("{what}: the decoded player's Java JSON is not the stored one"));
                    }
                    Ok(Candidate {
                        position_id: c["positionId"].as_str().ok_or("positionId")?.to_string(),
                        position_name: c["positionName"].as_str().ok_or("positionName")?.to_string(),
                        player,
                    })
                })
                .collect()
        };
        let side = |x: &Value, what: &str| -> Result<Candidates, String> {
            Ok(Candidates { raise: cands(&x["raise"], what)?, hire: cands(&x["hire"], what)?, rookie: cands(&x["rookie"], what)? })
        };
        let strings = |x: &Value, what: &str| -> Result<Vec<String>, String> {
            x.as_array()
                .ok_or_else(|| format!("{what} missing"))?
                .iter()
                .map(|s| s.as_str().map(str::to_string).ok_or_else(|| format!("{what}: not a string")))
                .collect()
        };
        let s = &v["slotMap"];
        let teams = strings(&s["teams"], "slotMap.teams")?;
        let slots = SlotMap {
            ids: strings(&s["ids"], "slotMap.ids")?,
            teams: [teams.first().cloned().unwrap_or_default(), teams.get(1).cloned().unwrap_or_default()],
            customs: strings(&s["customs"], "slotMap.customs")?,
            raise: [strings(&s["raise"][0], "slotMap.raise")?, strings(&s["raise"][1], "slotMap.raise")?],
        };
        let custom_spellings = strings(&v["customSpellings"], "customSpellings")?;
        if custom_spellings.len() != slots.customs.len() {
            return Err("customSpellings: not one per custom keyword".into());
        }
        Ok(MatchStatic {
            home: team(&v["teamHome"], "teamHome")?,
            away: team(&v["teamAway"], "teamAway")?,
            candidates: [side(&v["candidatesHome"], "candidatesHome")?, side(&v["candidatesAway"], "candidatesAway")?],
            options,
            rules,
            server_revision,
            defect_fixes,
            slots,
            custom_spellings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::{AgentKind, Player as Agent};
    use crate::jobs::{GameSpec, Side};
    use ffb_engine::game_engine::GameEngine;
    use ffb_engine::step::GameState;

    fn spec(home: &str, away: &str) -> GameSpec {
        GameSpec { home: Side::parse(home).unwrap(), away: Side::parse(away).unwrap(), opts: Vec::new() }
    }

    fn started(seed: u64, s: &GameSpec) -> GameState {
        if (s.home.star.is_some() || s.away.star.is_some()) && std::env::var_os("FFB_STARS_DIR").is_none() {
            std::env::set_var("FFB_STARS_DIR", crate::jobs::root().join("data/star_players"));
        }
        crate::jobs::new_oracle_game_with(seed, s, &[])
    }

    /// Plays a started game to its end with the random agent; the reports of the whole game.
    fn play_out(gs: &mut GameState, seed: u64) {
        let mut a = Agent::new(AgentKind::Random, seed);
        for _ in 0..100_000 {
            if gs.is_finished() || gs.current_prompt().is_none() {
                break;
            }
            let side = gs.active_side();
            let act = a.act(gs);
            if gs.apply(side, act).is_err() {
                break;
            }
        }
    }

    fn report_jsons(gs: &GameState) -> Vec<Value> {
        gs.game.report_list.to_json_value()["reports"].as_array().cloned().unwrap_or_default()
    }

    /// `coachName`, `teamName`, `dedicatedFans`: the table's values are the ones the engine's
    /// reports of a played game carry (`coinThrow`, `prayerRoll`) and the modifiers read.
    #[test]
    fn the_team_needs_are_the_engine_reports_values() {
        for (s, seeds) in [(spec("lineman", "lineman"), 1..=3u64), (spec("human", "orc"), 1..=3)] {
            for seed in seeds {
                let mut gs = started(seed, &s);
                let ms = MatchStatic::from_game(&gs.game).unwrap();
                for home in [true, false] {
                    let t = if home { &gs.game.team_home } else { &gs.game.team_away };
                    assert_eq!(ms.coach_name(home), t.coach);
                    assert_eq!(ms.team_name(home), t.name);
                    assert_eq!(ms.dedicated_fans(home), t.dedicated_fans);
                }
                play_out(&mut gs, seed);
                let reports = report_jsons(&gs);
                let mut coins = 0;
                for r in &reports {
                    match r["reportId"].as_str() {
                        Some("coinThrow") => {
                            coins += 1;
                            let c = r["coach"].as_str().unwrap();
                            assert!(c == ms.coach_name(true) || c == ms.coach_name(false), "{c}");
                        }
                        Some("prayerRoll") => {
                            let home = r["homeTeam"].as_bool().unwrap();
                            assert_eq!(r["teamName"].as_str().unwrap(), ms.team_name(home));
                        }
                        _ => {}
                    }
                }
                assert!(coins >= 1, "{} seed {seed}: no coin throw in {} reports", s.home.text(), reports.len());
            }
        }
    }

    /// `raisePositionName`, `hireName`: the candidates are the engine's raise positions and the
    /// roster's hireable positions, in their orders, with the engine's names; each template is
    /// the engine's `Player::from_position` of that position.
    #[test]
    fn the_candidates_are_the_engines_positions() {
        for s in [spec("human", "orc"), spec("necromantic", "undead"), spec("human+star.morg_n_thorg", "orc+star.varag_ghoul_chewer")] {
            let gs = started(1, &s);
            let g = &gs.game;
            let ms = MatchStatic::from_game(g).unwrap();
            for (t, home) in [(0, true), (1, false)] {
                let raise = crate::convert::raise_positions(g, home);
                assert_eq!(ms.candidates[t].raise.len(), raise.len());
                for (i, pos) in raise.iter().enumerate() {
                    assert_eq!(ms.raise_position_name(home, i), Some(pos.name.as_str()));
                    assert_eq!(ms.slots.raise[t][i], pos.id);
                }
                let team = if home { &g.team_home } else { &g.team_away };
                let roster = roster_of(g, team);
                let hireable: Vec<_> = roster.iter().flat_map(|r| r.positions.iter()).filter(|p| p.player_type != PlayerType::Irregular).collect();
                assert_eq!(ms.candidates[t].hire.len(), hireable.len(), "{}", s.home.text());
                for (i, pos) in hireable.iter().enumerate() {
                    assert_eq!(ms.hire_name(home, i), Some(pos.name.as_str()));
                    assert_eq!(ms.hire_name_of(home, &pos.id), Some(pos.name.as_str()));
                    if matches!(pos.player_type, PlayerType::Star | PlayerType::InfamousStaff) {
                        let engine = Player::from_position("hire candidate", pos.name.clone(), 0, pos);
                        assert_eq!(ms.candidates[t].hire[i].player.to_json_value(g.rules).unwrap(), engine.to_json_value(g.rules).unwrap());
                    }
                }
            }
            assert!(ms.candidates.iter().any(|c| !c.hire.is_empty()), "{}: no hire candidate", s.home.text());
        }
    }

    /// `customKeywordSpelling`: every custom key of the slot map has the roster's spelling, the
    /// one `Keyword::get_name` gives the engine's `gettingEvenRoll`; `unzapPlayers`: the fielded
    /// player's JSON is the engine's player's.
    #[test]
    fn the_keyword_and_player_needs_are_the_engines() {
        for s in [spec("human", "orc"), spec("lineman", "lineman"), spec("human+star.morg_n_thorg", "orc+star.varag_ghoul_chewer")] {
            let gs = started(2, &s);
            let g = &gs.game;
            let ms = MatchStatic::from_game(g).unwrap();
            for (i, key) in ms.slots.customs.iter().enumerate() {
                let spelled = ms.custom_keyword_spelling(key).unwrap();
                assert_eq!(spelled.trim().to_lowercase(), *key);
                assert_eq!(ms.custom_keyword_spelling_at((ffb_fast::state::keyword::OFFICIAL + i) as u8), Some(spelled));
            }
            for p in g.team_home.players.iter().chain(g.team_away.players.iter()) {
                assert_eq!(ms.unzap_player_json(&p.id).unwrap(), p.to_json_value(g.rules).unwrap());
            }
            assert_eq!(ms.slots, SlotMap::of(g).unwrap());
        }
        // The rosters above may carry no custom keyword and nobody is zapped at the start: a
        // custom keyword written with the roster's own case and blanks, and a zapped player.
        let gs = started(2, &spec("human", "orc"));
        let mut g = gs.game.clone();
        g.team_home.players[0].keywords.push(" Sewer Dweller ".to_string());
        let original = g.team_home.players[1].clone();
        let zap = ffb_model::model::zapped_player::ZappedPlayer::new(
            original.clone(),
            ffb_model::model::zapped_position::ZappedPosition::new_bb2020("zapped".into(), "Zapped".into()),
        );
        g.add_zapped_player(zap);
        assert_ne!(g.team_home.players[1].to_json_value(g.rules).unwrap(), original.to_json_value(g.rules).unwrap(), "the team holds the frog");
        let ms = MatchStatic::from_game(&g).unwrap();
        let key = ms.slots.customs.iter().find(|k| k.contains("sewer")).expect("the custom keyword's key").clone();
        let engine = ffb_model::enums::Keyword::for_name_at(" Sewer Dweller ", g.server_revision).get_name().to_string();
        assert_eq!(ms.custom_keyword_spelling(&key), Some(engine.as_str()));
        assert_eq!(ms.unzap_player_json(&original.id).unwrap(), original.to_json_value(g.rules).unwrap());
    }

    /// The fast start path: the table from the teams as `jobs::side_team` loads them and the
    /// harness's options equals the one from the engine's started game in every need, the
    /// options and the candidates.
    #[test]
    fn the_start_path_table_is_the_entry_path_table() {
        for s in [spec("lineman", "lineman"), spec("human", "orc"), spec("human+star.morg_n_thorg", "orc+star.varag_ghoul_chewer")] {
            let gs = started(1, &s);
            let entry = MatchStatic::from_game(&gs.game).unwrap();
            let (home, away) = if s.is_plain() {
                (crate::jobs::make_team(&s.home.name, "home"), crate::jobs::make_team(&s.away.name, "away"))
            } else {
                (crate::jobs::side_team(&s.home, "home"), crate::jobs::side_team(&s.away, "away"))
            };
            let start = MatchStatic::from_teams(home, away, ffb_parity::harness_api::BASELINE_SETUP_OPTIONS, Rules::Bb2025).unwrap();
            assert_eq!(start.options.to_json_value(), entry.options.to_json_value());
            assert_eq!((start.rules, start.server_revision, start.defect_fixes), (entry.rules, entry.server_revision, entry.defect_fixes));
            for home in [true, false] {
                assert_eq!(start.coach_name(home), entry.coach_name(home));
                assert_eq!(start.team_name(home), entry.team_name(home));
                assert_eq!(start.dedicated_fans(home), entry.dedicated_fans(home));
            }
            assert_eq!(start.slots, entry.slots, "{}", s.home.text());
            assert_eq!(start.custom_spellings, entry.custom_spellings);
            for t in 0..2 {
                let names = |c: &[Candidate]| c.iter().map(|c| (c.position_id.clone(), c.position_name.clone())).collect::<Vec<_>>();
                assert_eq!(names(&start.candidates[t].raise), names(&entry.candidates[t].raise));
                assert_eq!(names(&start.candidates[t].hire), names(&entry.candidates[t].hire));
                assert_eq!(names(&start.candidates[t].rookie), names(&entry.candidates[t].rookie));
            }
            for p in entry.home.players.iter().chain(entry.away.players.iter()) {
                assert_eq!(start.unzap_player_json(&p.id).unwrap(), entry.unzap_player_json(&p.id).unwrap(), "{}", p.id);
            }
        }
    }

    /// The codec: decode(encode(x)) encodes to the same JSON, answers every need the same, and
    /// its teams in the engine's game give the engine's state hash.
    #[test]
    fn the_codec_round_trips() {
        for s in [spec("lineman", "lineman"), spec("human", "orc"), spec("human+star.morg_n_thorg", "orc+star.varag_ghoul_chewer")] {
            let gs = started(3, &s);
            let ms = MatchStatic::from_game(&gs.game).unwrap();
            let j = ms.to_json().unwrap();
            let text = serde_json::to_string(&j).unwrap();
            let back = MatchStatic::from_json(&serde_json::from_str(&text).unwrap()).unwrap();
            let strip_engine = |mut v: Value| {
                // The serde form of a team holds hash sets (used skills): compare it by value.
                for k in ["teamHome", "teamAway"] {
                    v[k]["engine"] = Value::Null;
                }
                for k in ["candidatesHome", "candidatesAway"] {
                    for kind in ["raise", "hire", "rookie"] {
                        for c in v[k][kind].as_array_mut().unwrap() {
                            c["engine"] = Value::Null;
                        }
                    }
                }
                v
            };
            assert_eq!(strip_engine(back.to_json().unwrap()), strip_engine(j.clone()));
            let mut g = gs.game.clone();
            g.team_home = back.home.clone();
            g.team_away = back.away.clone();
            assert_eq!(ffb_model::util::state_hash::state_hash(&g), gs.state_hash_str(), "{}", s.home.text());
            for home in [true, false] {
                assert_eq!(back.coach_name(home), ms.coach_name(home));
                assert_eq!(back.team_name(home), ms.team_name(home));
                assert_eq!(back.dedicated_fans(home), ms.dedicated_fans(home));
                for i in 0..ms.candidates[!home as usize].raise.len() {
                    assert_eq!(back.raise_position_name(home, i), ms.raise_position_name(home, i));
                }
                for i in 0..ms.candidates[!home as usize].hire.len() {
                    assert_eq!(back.hire_name(home, i), ms.hire_name(home, i));
                }
            }
            assert_eq!(back.slots, ms.slots);
            assert_eq!(back.custom_spellings, ms.custom_spellings);
            assert_eq!(back.options.to_json_value(), ms.options.to_json_value());
            assert_eq!((back.rules, back.server_revision, back.defect_fixes), (ms.rules, ms.server_revision, ms.defect_fixes));
            for p in ms.home.players.iter().chain(ms.away.players.iter()) {
                assert_eq!(back.unzap_player_json(&p.id).unwrap(), ms.unzap_player_json(&p.id).unwrap());
            }
            // Another version is refused.
            let mut other = j.clone();
            other["matchStaticVersion"] = json!(MATCH_STATIC_VERSION + 1);
            assert!(MatchStatic::from_json(&other).is_err());
            // A changed Java form is refused (the self-check).
            let mut bent = j.clone();
            bent["teamHome"]["faithful"]["coach"] = json!("somebody else");
            assert!(MatchStatic::from_json(&bent).is_err());
        }
    }

    /// Why the codec keeps the serde form beside the Java JSON: a team decoded from the Java
    /// JSON alone (`Team::init_from`) loses the engine's caches, here the lineman's position
    /// cost and skill categories, and the roster id of a team without a roster.
    #[test]
    fn the_java_team_json_alone_loses_engine_fields() {
        let gs = started(1, &spec("lineman", "lineman"));
        let t = &gs.game.team_home;
        let mut back = Team::new();
        back.init_from(gs.game.rules, &t.to_json_value(gs.game.rules).unwrap()).unwrap();
        assert_eq!(back.to_json_value(gs.game.rules).unwrap(), t.to_json_value(gs.game.rules).unwrap(), "the Java JSON itself round-trips");
        assert_ne!(back.players[0].position_cost, t.players[0].position_cost);
        assert_ne!(back.players[0].skill_categories_normal, t.players[0].skill_categories_normal);
        assert_ne!(back.roster_id, t.roster_id);
    }
}
