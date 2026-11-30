//! Records an arena game as a replay the Java client can load (`--arena --replay-out <file>`).
//!
//! The file is what a Java server would send a replay client: the `serverGameState` of the start
//! and the replayable server commands (`serverModelSync`, `serverAddPlayer`) that follow. It is
//! built the way `ffb-server`'s `server_game_sync` builds the live stream (one model sync per
//! step that reported, the change list from `model_change_diff::diff`, proven by `self_check`),
//! only written to a file instead of a socket. `ffb-server` serves it with `FFB_REPLAY_FILE`.
use std::io::Write;

use ffb_engine::step::driver::DriverGameState;
use ffb_model::model::change::model_change_diff::{diff, list_to_json_value, self_check};
use ffb_model::model::game::Game;
use ffb_protocol::commands::server_command_game_state::ServerCommandGameState;
use serde_json::{json, Map, Value};

/// How many replay commands exist so far: the replay position at which the game looks the way
/// the deciding agent sees it now. `ModelAgent` stamps its requests with it (`"pos"`), so a logged
/// policy can be shown next to the right moment of the replay.
pub static REPLAY_POS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub struct ReplayRecorder {
    /// The game as the replay has it so far.
    synced: Game,
    reports_sent: usize,
    command_nr: i64,
    game_state: Value,
    commands: Vec<Value>,
    /// Syncs the diff could not express (their changes are carried by the next one that can).
    pub skipped: u32,
    /// The first few distinct reasons a sync was skipped.
    pub errors: Vec<String>,
}

/// A `null` field goes out as an absent key (see `server_game_sync::client_form`).
fn client_form(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}

impl ReplayRecorder {
    pub fn new(game: &Game) -> Self {
        let game_state = ServerCommandGameState::new(Some(game.clone())).to_json_value();
        Self {
            synced: game.clone(),
            reports_sent: game.report_list.get_reports().len(),
            command_nr: 0,
            game_state,
            commands: Vec::new(),
            skipped: 0,
            errors: Vec::new(),
        }
    }

    /// Call before `engine.apply`.
    pub fn before(&self, engine: &mut DriverGameState) {
        engine.begin_report_snapshots();
    }

    /// Call after `engine.apply`: one sync per step that reported, then the game as it is now.
    pub fn after(&mut self, engine: &mut DriverGameState) {
        for (game, reports) in engine.take_report_snapshots() {
            self.sync_to(game, Some(reports), &engine.game);
        }
        let now = engine.game.clone();
        self.sync_to(now, None, &engine.game);
        REPLAY_POS.store(self.commands.len(), std::sync::atomic::Ordering::Relaxed);
    }

    fn next_nr(&mut self) -> i64 {
        self.command_nr += 1;
        self.command_nr
    }

    /// `live` is the engine's game: a cloned `Game` carries an empty report list.
    fn new_reports(&mut self, upto: Option<usize>, live: &Game) -> Vec<Value> {
        let reports = live.report_list.get_reports();
        let end = upto.unwrap_or(reports.len()).min(reports.len());
        let start = self.reports_sent.min(end);
        let out = reports[start..end].iter().filter_map(|r| r.to_json()).map(client_form).collect();
        self.reports_sent = end;
        out
    }

    /// Java `sendAddPlayer` + what the client does with it (see `server_game_sync`).
    fn add_players(&mut self, after: &Game) {
        let Ok(after_json) = after.to_json_value() else { return };
        for home in [true, false] {
            let (b, a) = if home { (&self.synced.team_home, &after.team_home) } else { (&self.synced.team_away, &after.team_away) };
            let added: Vec<_> = a.players.iter().filter(|p| !b.has_player(&p.id)).cloned().collect();
            let team_key = if home { "teamHome" } else { "teamAway" };
            let team_id = a.id.clone();
            for player in added {
                let find = |list: &Value| {
                    list.as_array()
                        .and_then(|ps| ps.iter().find(|p| p["playerId"].as_str() == Some(player.id.as_str())))
                        .cloned()
                        .unwrap_or(Value::Null)
                };
                let player_json = find(&after_json[team_key]["playerArray"]);
                let result_json = find(&after_json["gameResult"][if home { "teamResultHome" } else { "teamResultAway" }]["playerResults"]);
                let state = after.field_model.player_state(&player.id).unwrap_or_default();
                let result = after.game_result.team_result(home).player_result(&player.id).cloned().unwrap_or_default();
                let mut o = Map::new();
                o.insert("netCommandId".into(), "serverAddPlayer".into());
                o.insert("commandNr".into(), self.next_nr().into());
                o.insert("teamId".into(), team_id.clone().into());
                o.insert("player".into(), player_json);
                o.insert("playerState".into(), (state.0 as i64).into());
                for k in ["sendToBoxReason", "sendToBoxTurn", "sendToBoxHalf"] {
                    o.insert(k.into(), result_json.get(k).cloned().unwrap_or(Value::Null));
                }
                self.commands.push(client_form(Value::Object(o)));
                let id = player.id.clone();
                let game = &mut self.synced;
                if home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
                game.field_model.set_player_state(&id, state);
                ffb_model::util::util_box::UtilBox::put_player_into_box(game, &id);
                let pr = game.game_result.team_result_mut(home).player_result_mut(&id);
                pr.send_to_box_reason = result.send_to_box_reason;
                pr.send_to_box_turn = result.send_to_box_turn;
                pr.send_to_box_half = result.send_to_box_half;
            }
        }
    }

    fn sync_to(&mut self, after: Game, upto: Option<usize>, live: &Game) {
        self.add_players(&after);
        // A player's temporary skills / modifiers / properties (a prayer, a kick-off event) have
        // no model change: Java sends them some other way. They are carried over silently -- the
        // replay then lacks that temporary entry on the player card, nothing else.
        for home in [true, false] {
            let (b, a) = if home { (&mut self.synced.team_home, &after.team_home) } else { (&mut self.synced.team_away, &after.team_away) };
            for p in &mut b.players {
                if let Some(q) = a.players.iter().find(|q| q.id == p.id) {
                    p.temporary_skills = q.temporary_skills.clone();
                    p.temporary_properties = q.temporary_properties.clone();
                    p.temporary_stat_mods = q.temporary_stat_mods.clone();
                    p.temporary_skill_sources = q.temporary_skill_sources.clone();
                    p.temporary_skills_map = q.temporary_skills_map.clone();
                    p.temporary_modifiers_map = q.temporary_modifiers_map.clone();
                    p.temporary_properties_map = q.temporary_properties_map.clone();
                }
            }
        }
        // Java: `PlayerResult.gainedHatred` is "not synced to clients" either (Getting Even).
        for home in [true, false] {
            let ids: Vec<String> = (if home { &after.team_home } else { &after.team_away }).players.iter().map(|p| p.id.clone()).collect();
            for id in ids {
                if let Some(r) = after.game_result.team_result(home).player_result(&id) {
                    let hatred = r.gained_hatred.clone();
                    if !hatred.is_empty() {
                        self.synced.game_result.team_result_mut(home).player_result_mut(&id).gained_hatred = hatred;
                    }
                }
            }
        }
        let list = match diff(&self.synced, &after).and_then(|l| self_check(&self.synced, &after, &l).map(|_| l).map_err(|e| vec![e])) {
            Ok(list) => list,
            Err(e) => {
                self.skipped += 1;
                let text: String = format!("{e:?}").chars().take(300).collect();
                if self.errors.len() < 6 && !self.errors.contains(&text) {
                    self.errors.push(text);
                }
                return;
            }
        };
        let reports = self.new_reports(upto, live);
        if list.is_empty() && reports.is_empty() {
            return;
        }
        let nr = self.next_nr();
        self.commands.push(json!({
            "netCommandId": "serverModelSync",
            "commandNr": nr,
            "modelChangeList": list_to_json_value(&list),
            "reportList": { "reports": reports },
            "sound": Value::Null,
            "gameTime": after.game_time,
            "turnTime": after.turn_time,
        }));
        self.synced = after;
    }

    /// JSON: `{"gameState": serverGameState, "commands": [...], "teams": [home, away], "edition"}`.
    pub fn write(&self, path: &str, teams: [&str; 2], edition: &str) -> std::io::Result<()> {
        let doc = json!({ "gameState": self.game_state, "commands": self.commands, "teams": teams, "edition": edition });
        std::fs::File::create(path)?.write_all(doc.to_string().as_bytes())
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }
}
