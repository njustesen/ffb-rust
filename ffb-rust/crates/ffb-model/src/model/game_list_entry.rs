use serde::{Deserialize, Serialize};
use crate::model::game::Game;
use crate::util::java_json as j;

/// 1:1 translation of com.fumbbl.ffb.GameListEntry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameListEntry {
    pub game_id: i64,
    /// Java `fStarted` (a `Date`), kept as the `yyyy-MM-dd'T'HH:mm:ss.SSS` text Java's JSON writes.
    pub started: Option<String>,
    pub team_home_id: Option<String>,
    pub team_home_name: Option<String>,
    pub team_home_coach: Option<String>,
    pub team_away_id: Option<String>,
    pub team_away_name: Option<String>,
    pub team_away_coach: Option<String>,
}

impl GameListEntry {
    pub fn new() -> Self { Self::default() }

    /// Java `init(Game)` (:55-66).
    pub fn init(&mut self, game: Option<&Game>) {
        if let Some(game) = game {
            self.game_id = game.id as i64;
            self.started = game.started.clone();
            self.team_home_id = Some(game.team_home.id.clone());
            self.team_home_name = Some(game.team_home.name.clone());
            self.team_home_coach = Some(game.team_home.coach.clone());
            self.team_away_id = Some(game.team_away.id.clone());
            self.team_away_name = Some(game.team_away.name.clone());
            self.team_away_coach = Some(game.team_away.coach.clone());
        }
    }

    pub fn get_game_id(&self) -> i64 { self.game_id }
    pub fn get_started(&self) -> Option<&str> { self.started.as_deref() }
    pub fn get_team_home_id(&self) -> Option<&str> { self.team_home_id.as_deref() }
    pub fn get_team_home_name(&self) -> Option<&str> { self.team_home_name.as_deref() }
    pub fn get_team_home_coach(&self) -> Option<&str> { self.team_home_coach.as_deref() }
    pub fn get_team_away_id(&self) -> Option<&str> { self.team_away_id.as_deref() }
    pub fn get_team_away_name(&self) -> Option<&str> { self.team_away_name.as_deref() }
    pub fn get_team_away_coach(&self) -> Option<&str> { self.team_away_coach.as_deref() }

    /// Java `toJsonValue()` (:187-198): all eight keys, null when unset.
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "gameId": self.game_id,
            "started": j::string_or_null(self.started.as_deref()),
            "teamHomeId": self.team_home_id,
            "teamHomeName": self.team_home_name,
            "teamHomeCoach": self.team_home_coach,
            "teamAwayId": self.team_away_id,
            "teamAwayName": self.team_away_name,
            "teamAwayCoach": self.team_away_coach,
        })
    }

    /// Java `initFrom(source, jsonValue)` (:200-211).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let s = |k: &str| json.get(k).and_then(|v| v.as_str()).map(str::to_string);
        Self {
            game_id: json.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0),
            started: s("started"),
            team_home_id: s("teamHomeId"),
            team_home_name: s("teamHomeName"),
            team_home_coach: s("teamHomeCoach"),
            team_away_id: s("teamAwayId"),
            team_away_name: s("teamAwayName"),
            team_away_coach: s("teamAwayCoach"),
        }
    }
}
