//! Games beyond the plain matrix (docs/fast/COVERAGE_PLAN.md §3): skill and stat squads, a star
//! hired per side, game options per job, inducement cash.
//!
//! A matchup line of `fast-bench --diff --matchups FILE` is
//! `HOME[+star.X][@dir] AWAY[+star.Y][@dir] [A-B] [opts=k=v,k=v..]`:
//! - `+star.X` hires catalogue star `star.X` (data/star_players/bb2025.json) on that side, as
//!   `ffb-parity --home-star` / `--away-star` do;
//! - `@dir` loads the side's team file from `dir/bb2025/team_NAME.json` (a relative `dir` is
//!   taken from the checkout root); without it a name ending in `_sk` loads from
//!   `data/teams_skills`, `_st` from `data/teams_stats`, any other from `FFB_TEAMS_DIR`;
//! - `opts=` adds game options (Java names) after the base list, later entries winning.
//!
//! A line without any of these is a plain job: its game is `harness::new_oracle_game`, its
//! recording keeps its old place and identity in the cache.
//!
//! Why this file builds teams through the environment: the cache key (`build.rs`) hashes the
//! engine crates (ffb-parity included) and the bridge's view files (`harness.rs`, `view.rs`, ..);
//! an edit there would void every recording of the matrix. The parity crate reads the team
//! directory and the stars from `FFB_TEAMS_DIR` / `FFB_HOME_STAR` / `FFB_AWAY_STAR` when it
//! builds a team, and nowhere else; so every team of this process is built here under one lock,
//! with those variables set for the job and put back after it.

use crate::harness::AgentKind;
#[cfg(test)]
use crate::harness::new_oracle_game;
use crate::runner::{diff_game_on, Ledger};
use crate::view::Live;
use ffb_engine::action::Action as EngineAction;
use ffb_engine::step::GameState;
use ffb_model::enums::Rules;
use ffb_model::model::team::Team;
use std::sync::Mutex;

/// The checkout root (this crate is `crates/ffb-fast-bridge`).
pub fn root() -> std::path::PathBuf {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).to_path_buf()
}

/// One side of a matchup line.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Side {
    pub name: String,
    pub star: Option<String>,
    pub dir: Option<String>,
}

impl Side {
    /// `NAME[+star.X][@dir]` (the two suffixes in either order).
    pub fn parse(text: &str) -> Result<Side, String> {
        let mut side = Side::default();
        let mut name = String::new();
        // Split at '+' and '@', keeping which one opened each part.
        let mut part = String::new();
        let mut opener: Option<char> = None;
        let flush =|opener: Option<char>, part: &mut String, side: &mut Side, name: &mut String| -> Result<(), String> {
            let p = std::mem::take(part);
            match opener {
                None => *name = p,
                Some('+') if p.starts_with("star.") && p.len() > 5 => {
                    if side.star.replace(p).is_some() {
                        return Err(format!("{text}: two stars"));
                    }
                }
                Some('@') if !p.is_empty() => {
                    if side.dir.replace(p).is_some() {
                        return Err(format!("{text}: two directories"));
                    }
                }
                Some(c) => return Err(format!("{text}: bad part after '{c}': {p:?}")),
            }
            Ok(())
        };
        for c in text.chars() {
            if c == '+' || c == '@' {
                flush(opener, &mut part, &mut side, &mut name)?;
                opener = Some(c);
            } else {
                part.push(c);
            }
        }
        flush(opener, &mut part, &mut side, &mut name)?;
        if name.is_empty() {
            return Err(format!("{text}: no roster name"));
        }
        side.name = name;
        Ok(side)
    }

    pub fn plain(name: &str) -> Side {
        Side { name: name.to_string(), star: None, dir: None }
    }

    /// No star and no team directory of its own: a name ending in `_sk` / `_st` has one (its
    /// squad directory) even without `@dir`. (Until 12-26 such a name counted as plain, and
    /// `harness::new_oracle_game`, which reads `FFB_TEAMS_DIR` whatever the name, fielded the
    /// lineman fallback team for it: the plain squad lines of the skill and forced sets played
    /// lineman games.)
    pub fn is_plain(&self) -> bool {
        self.star.is_none() && self.team_dir().is_none()
    }

    /// The text of the side as a line writes it.
    pub fn text(&self) -> String {
        let mut s = self.name.clone();
        if let Some(x) = &self.star {
            s.push('+');
            s.push_str(x);
        }
        if let Some(d) = &self.dir {
            s.push('@');
            s.push_str(d);
        }
        s
    }

    /// The directory the side's team file is read from, or `None` for `FFB_TEAMS_DIR`.
    pub fn team_dir(&self) -> Option<std::path::PathBuf> {
        if let Some(d) = &self.dir {
            let p = std::path::PathBuf::from(d);
            return Some(if p.is_absolute() { p } else { root().join(p) });
        }
        if self.name.ends_with("_sk") {
            Some(root().join("data/teams_skills"))
        } else if self.name.ends_with("_st") {
            Some(root().join("data/teams_stats"))
        } else {
            None
        }
    }
}

/// A job's game: two sides and the options it adds.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct GameSpec {
    pub home: Side,
    pub away: Side,
    pub opts: Vec<(String, String)>,
}

impl GameSpec {
    pub fn plain(home: &str, away: &str) -> GameSpec {
        GameSpec { home: Side::plain(home), away: Side::plain(away), opts: Vec::new() }
    }

    /// No star, no directory, no options: the game of `harness::new_oracle_game`.
    pub fn is_plain(&self) -> bool {
        self.home.is_plain() && self.away.is_plain() && self.opts.is_empty()
    }

    /// `k=v,k=v` (the value of `opts=`).
    pub fn parse_opts(text: &str) -> Result<Vec<(String, String)>, String> {
        text.split(',')
            .filter(|e| !e.trim().is_empty())
            .map(|e| {
                let (k, v) = e.split_once('=').ok_or_else(|| format!("opts entry without '=': {e}"))?;
                Ok((k.trim().to_string(), v.trim().to_string()))
            })
            .collect()
    }

    /// What a plain job does not have, as text (empty for a plain job): the cache identity's
    /// extra part.
    pub fn extra(&self) -> String {
        if self.is_plain() {
            return String::new();
        }
        let opts: Vec<String> = self.opts.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{}|{}|{}", self.home.text(), self.away.text(), opts.join(","))
    }

    /// A short fixed tag of [`GameSpec::extra`] (FNV-1a, 64 bits) for paths.
    pub fn tag(&self) -> String {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.extra().bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{h:016x}")
    }

    /// The job's game options after the base list: `freeInducementCash` when the run gives cash
    /// (`FFB_INDUCEMENT_CASH`, `--inducement-cash`), then the line's own.
    pub fn options(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(cash) = inducement_cash() {
            out.push(("freeInducementCash".to_string(), cash));
        }
        out.extend(self.opts.iter().cloned());
        out
    }
}

/// (m37 r19) The digest of the two team files a game reads (SHA-256, 16 hex digits), for the
/// cache identity: the team directories (`data/teams*`, any `@dir`) are not in the build key
/// (`build.rs`). A side's file is `DIR/bb2025/team_NAME.json` with `DIR` its own directory
/// ([`Side::team_dir`]) or `FFB_TEAMS_DIR` (what `harness_api::make_team` reads); its bytes
/// with CRLF read as LF, or "absent" (the parity harness then builds the team from the roster,
/// which is compiled in and in the key). Stars come from `data/star_players`, in the key.
pub fn team_files_digest(spec: &GameSpec) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for side in [&spec.home, &spec.away] {
        let dir = side.team_dir().or_else(|| std::env::var_os("FFB_TEAMS_DIR").map(std::path::PathBuf::from));
        let bytes = dir
            .map(|d| d.join("bb2025").join(format!("team_{}.json", side.name)))
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| match String::from_utf8(b) {
                Ok(t) => t.replace("\r\n", "\n").into_bytes(),
                Err(e) => e.into_bytes(),
            });
        match bytes {
            Some(b) => {
                h.update((b.len() as u64).to_le_bytes());
                h.update(&b);
            }
            None => h.update(b"absent"),
        }
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `FFB_INDUCEMENT_CASH`, when set and not empty.
pub fn inducement_cash() -> Option<String> {
    std::env::var("FFB_INDUCEMENT_CASH").ok().filter(|s| !s.is_empty())
}

/// Every team of this process is built under this lock (see the module text).
pub(crate) static TEAMS: Mutex<()> = Mutex::new(());

/// `harness_api::make_team` under the team lock (for a caller outside a job).
pub fn make_team(name: &str, which: &str) -> Team {
    let _lock = TEAMS.lock().unwrap_or_else(|e| e.into_inner());
    ffb_parity::harness_api::make_team(name, which, "bb2025")
}

/// Sets environment variables for the life of the value, and puts the old values back.
struct EnvGuard(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl EnvGuard {
    fn set(&mut self, k: &'static str, v: Option<&std::ffi::OsStr>) {
        self.0.push((k, std::env::var_os(k)));
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..).rev() {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

/// The team of one side, as `harness_api::make_team` builds it with the side's directory and
/// star. Call with the lock held.
fn side_team_locked(side: &Side, which: &str) -> Team {
    let mut env = EnvGuard(Vec::new());
    if let Some(dir) = side.team_dir() {
        env.set("FFB_TEAMS_DIR", Some(dir.as_os_str()));
    }
    let star_var = if which == "away" { "FFB_AWAY_STAR" } else { "FFB_HOME_STAR" };
    env.set(star_var, side.star.as_deref().map(std::ffi::OsStr::new));
    if side.star.is_some() && std::env::var_os("FFB_STARS_DIR").is_none() {
        let dir = root().join("data/star_players");
        env.set("FFB_STARS_DIR", Some(dir.as_os_str()));
    }
    let team = ffb_parity::harness_api::make_team(&side.name, which, "bb2025");
    drop(env);
    team
}

/// The team of one side (`which`: `"home"` / `"away"`).
pub fn side_team(side: &Side, which: &str) -> Team {
    let _lock = TEAMS.lock().unwrap_or_else(|e| e.into_inner());
    side_team_locked(side, which)
}

/// Whether a team is the parity harness's lineman fallback (`make_lineman_team`: eleven players
/// named `"{side} Player {nr}"`, every one of the position `lineman`), which `make_team` fields
/// silently when it finds neither a team file nor a roster for the name.
pub fn is_lineman_team(team: &Team) -> bool {
    !team.players.is_empty()
        && team.players.iter().all(|p| p.position_id == "lineman" && p.name.ends_with(&format!(" Player {}", p.nr)))
}

/// The guard against a matchup line that names a team the harness cannot find: a side whose
/// name is not the lineman team's must not be fielded as the lineman fallback (12-26: the plain
/// squad lines had played lineman games in every run). Panics, so the run stops.
fn not_the_fallback(side: &Side, team: &Team) {
    let lineman_name = side.name == "lineman" || side.name.starts_with("teamLinemanParity");
    assert!(lineman_name || !is_lineman_team(team), "matchup side {:?} was fielded as the lineman fallback team (no team file or roster for it)", side.text());
}

/// The oracle game of a job: `harness::new_oracle_game` for a plain job without inducement
/// cash; otherwise the same construction with the job's teams and the base options followed by
/// [`GameSpec::options`] and `extra_opts`.
pub fn new_oracle_game_with(seed: u64, spec: &GameSpec, extra_opts: &[(String, String)]) -> GameState {
    let mut opts = spec.options();
    opts.extend(extra_opts.iter().cloned());
    let (home, away) = {
        let _lock = TEAMS.lock().unwrap_or_else(|e| e.into_inner());
        if spec.is_plain() && opts.is_empty() {
            let g = crate::harness::new_oracle_game_locked(seed, &spec.home.name, &spec.away.name);
            not_the_fallback(&spec.home, &g.game.team_home);
            not_the_fallback(&spec.away, &g.game.team_away);
            return g;
        }
        (side_team_locked(&spec.home, "home"), side_team_locked(&spec.away, "away"))
    };
    not_the_fallback(&spec.home, &home);
    not_the_fallback(&spec.away, &away);
    let mut options: Vec<(&str, &str)> = ffb_parity::harness_api::BASELINE_SETUP_OPTIONS.to_vec();
    options.extend(opts.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    GameState::new_full_pregame(home, away, Rules::Bb2025, seed, &options)
}

/// The live engine of a job with its agent. (`view::Live` builds its own game from two names;
/// it is built on the lineman game, the cheapest, and given the job's game. The agent depends on
/// the seed and the kind only.)
pub(crate) fn live_for<'t>(
    seed: u64,
    spec: &GameSpec,
    agent: AgentKind,
    tweak: crate::view::Tweak<'t>,
) -> Live<'t> {
    let g = new_oracle_game_with(seed, spec, &[]);
    let mut live = Live::new(seed, "lineman", "lineman", agent, tweak);
    live.g = g;
    live
}

/// `runner::diff_game` for a job.
pub fn diff_game_spec(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    let tweak = |_: &GameState, _: usize, a: EngineAction| a;
    let mut live = live_for(seed, spec, agent, &tweak);
    if let Err(m) = diff_game_on(seed, &mut live, ledger) {
        unreachable!("the live engine answers every question: {m:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::diff_game;
    use ffb_engine::game_engine::GameEngine;

    /// A squad name (`_sk`, `_st`) is not plain even without `@dir`, and its game fields the
    /// squad (12-26: the plain squad lines had fielded the lineman fallback); a name the harness
    /// cannot find stops the run instead of playing the fallback.
    #[test]
    fn a_squad_line_fields_its_squad_and_an_unknown_name_stops() {
        // The defect: with FFB_TEAMS_DIR at `data/teams` (as `fast-bench --diff` sets it) the
        // harness's own game of a squad name was the lineman fallback. Not asserted here: what
        // `new_oracle_game` finds depends on the process environment, which other tests share.
        let spec = GameSpec::plain("human_sk", "orc_sk");
        assert!(!spec.is_plain());
        let g = new_oracle_game_with(1, &spec, &[]);
        assert!(!is_lineman_team(&g.game.team_home) && !is_lineman_team(&g.game.team_away));
        assert!(g.game.team_home.players.iter().any(|p| !p.extra_skills.is_empty()), "the skill squad's advancements");
        assert!(is_lineman_team(&make_team("lineman", "home")));
        assert!(GameSpec::plain("human", "orc").is_plain());
        let unknown = std::panic::catch_unwind(|| new_oracle_game_with(1, &GameSpec::plain("no_such_team", "human"), &[]));
        assert!(unknown.is_err());
    }

    #[test]
    fn a_side_reads_its_star_and_directory() {
        assert_eq!(Side::parse("human").unwrap(), Side::plain("human"));
        let s = Side::parse("human_sk+star.griff_oberwald@data/x").unwrap();
        assert_eq!(s.name, "human_sk");
        assert_eq!(s.star.as_deref(), Some("star.griff_oberwald"));
        assert_eq!(s.dir.as_deref(), Some("data/x"));
        assert_eq!(Side::parse(&s.text()).unwrap(), s);
        assert_eq!(Side::parse("orc@d+star.a").unwrap().star.as_deref(), Some("star.a"));
        assert!(Side::parse("orc+griff").is_err());
        assert!(Side::parse("+star.a").is_err());
        assert!(Side::parse("orc+star.a+star.b").is_err());
        assert_eq!(GameSpec::parse_opts("a=1, b=true").unwrap(), vec![("a".into(), "1".into()), ("b".into(), "true".into())]);
        assert!(GameSpec::parse_opts("a").is_err());
    }

    /// A plain job is the game of `new_oracle_game`, keeps no extra identity, and its diff game
    /// gives the ledger of `diff_game`.
    #[test]
    fn a_plain_job_is_the_old_game() {
        let spec = GameSpec::plain("skaven", "dwarf");
        assert!(spec.is_plain());
        assert_eq!(spec.extra(), "");
        if inducement_cash().is_none() {
            let a = new_oracle_game_with(7, &spec, &[]);
            let b = new_oracle_game(7, "skaven", "dwarf");
            assert_eq!(a.state_hash(), b.state_hash());
            let (mut la, mut lb) = (Ledger::default(), Ledger::default());
            diff_game_spec(7, &spec, AgentKind::Random, &mut la);
            diff_game(7, "skaven", "dwarf", AgentKind::Random, &mut lb);
            assert_eq!(la, lb);
        }
    }

    /// A skill squad loads from data/teams_skills, a star joins its side, an option is set.
    /// Ignored in the normal run: it sets the team variables of the process, which other tests
    /// read without the lock of this file (run it alone: `jobs::tests::a_job_builds --ignored`).
    #[test]
    #[ignore]
    fn a_job_builds_its_squads_stars_and_options() {
        let plain = side_team(&Side::plain("human"), "home");
        let sk = side_team(&Side::plain("human_sk"), "home");
        let extra = |t: &Team| t.players.iter().filter(|p| !p.extra_skills.is_empty()).count();
        assert_eq!(extra(&plain), 0);
        assert!(extra(&sk) > 0, "human_sk has advancements");
        let star = side_team(&Side::parse("human+star.griff_oberwald").unwrap(), "home");
        assert_eq!(star.players.len(), plain.players.len() + 1);
        // The lock puts the environment back.
        assert_eq!(std::env::var_os("FFB_HOME_STAR"), None);
        let spec = GameSpec {
            home: Side::plain("human_sk"),
            away: Side::parse("orc+star.morg_n_thorg").unwrap(),
            opts: vec![("foulBonus".into(), "true".into())],
        };
        assert!(!spec.is_plain());
        assert_ne!(spec.tag(), GameSpec::plain("human_sk", "orc").tag());
        let g = new_oracle_game_with(3, &spec, &[]);
        assert!(g.game().options.is_enabled("foulBonus"));
        let mut l = Ledger::default();
        diff_game_spec(3, &spec, AgentKind::Random, &mut l);
        assert!(l.decisions > 100, "{l:?}");
        assert!(l.differences.is_empty(), "{:?}", l.differences);
    }
}
