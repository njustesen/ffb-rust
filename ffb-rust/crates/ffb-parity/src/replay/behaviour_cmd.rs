//! `ffb-replay behaviour <out.jsonl> <games_dir> <dir|file>...` -- the behaviour features of the
//! human games (`behaviour.rs`, the same code that measures the model's games in the arena), and
//! the two teams of every replay as they stood at the first kick-off, for the model to play the
//! same match-up (`ffb-parity --arena --replay-game`). Rust-only tooling for ml/game_bc.
//!
//! One line per replay in `<out.jsonl>`: {"replay", "home": {...}, "away": {...} (behaviour.rs),
//! "pregame": per side the race, team value, the players hired for this game (star players,
//! mercenaries, ...) and the inducement set, "error", "end_check"}.
//! `<games_dir>/<id>.json` is the Java JSON of the game at the first kick-off: both teams with the
//! players hired for the game, temporary enhancements removed, and the game options.

use super::behaviour::Behaviour;
use super::replay_report::ReplayReport;
use super::states::SyncHook;
use super::{ffbr, states};
use ffb_model::enums::PlayerType;
use ffb_model::model::game::Game;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

fn hired(game: &Game, home: bool) -> Vec<Value> {
    let team = if home { &game.team_home } else { &game.team_away };
    team.players
        .iter()
        .filter(|p| !matches!(p.player_type, PlayerType::Regular | PlayerType::BigGuy | PlayerType::Irregular))
        .map(|p| json!({"name": p.name, "type": p.player_type.name(), "position": p.position_id, "cost": p.position_cost}))
        .collect()
}

/// The behaviour tracker over a replay's syncs: the referee and bribe reports of a sync come
/// before its state, the state then goes to `Behaviour::observe`; plus the game at the first kick-off.
struct Hook {
    tracker: Behaviour,
    start: Option<Game>,
}

impl SyncHook for Hook {
    fn pre(&mut self, _command: usize, _game: &Game, reports: &[ReplayReport]) {
        for r in reports {
            self.tracker.replay_report(r.id, &r.json);
        }
    }

    fn post(&mut self, _command: usize, game: &Game) {
        if self.start.is_none() && game.half >= 1 {
            let mut g = game.clone();
            for team in [&mut g.team_home, &mut g.team_away] {
                for p in &mut team.players {
                    super::start_of_game::remove_all_enhancements(p);
                }
            }
            self.start = Some(g);
        }
        self.tracker.observe(game);
    }

    fn finish(&mut self, _game: &Game) {}
}

pub fn behaviour(out: &Path, games_dir: &Path, inputs: &[PathBuf]) -> i32 {
    let replays = ffbr::collect_inputs(inputs);
    if let Err(e) = std::fs::create_dir_all(games_dir) {
        eprintln!("cannot create {}: {e}", games_dir.display());
        return 2;
    }
    let mut file = match std::fs::File::create(out) {
        Ok(f) => std::io::BufWriter::new(f),
        Err(e) => {
            eprintln!("cannot write {}: {e}", out.display());
            return 2;
        }
    };
    let mut errors = 0u64;
    for (n, (id, path)) in replays.iter().enumerate() {
        let mut hook = Hook { tracker: Behaviour::default(), start: None };
        let result = states::replay_hook(path, &mut hook);
        let Hook { mut tracker, start } = hook;
        let mut line = tracker.finish();
        line["replay"] = json!(id);
        line["end_check"] = json!(result.end_check);
        if let Some(e) = &result.error {
            errors += 1;
            line["error"] = json!(e);
        }
        if let Some(g) = &start {
            match g.to_json_value() {
                Ok(v) => {
                    let side = |home: bool, key: &str| {
                        let team = if home { &g.team_home } else { &g.team_away };
                        json!({"race": team.race, "team_value": team.team_value, "treasury": team.treasury,
                               "hired": hired(g, home), "inducements": v[key]["inducementSet"]})
                    };
                    line["pregame"] = json!({"home": side(true, "turnDataHome"), "away": side(false, "turnDataAway")});
                    if let Err(e) = std::fs::write(games_dir.join(format!("{id}.json")), v.to_string()) {
                        eprintln!("write failed for {id}: {e}");
                        return 2;
                    }
                }
                Err(e) => line["error"] = json!(format!("game json: {e}")),
            }
        }
        if writeln!(file, "{line}").is_err() {
            return 2;
        }
        if (n + 1) % 50 == 0 {
            eprintln!("  [{}] {errors} replay errors", n + 1);
        }
    }
    println!("behaviour: {} replays, {errors} replay errors", replays.len());
    0
}
