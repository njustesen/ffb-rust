use serde::{Deserialize, Serialize};
use super::game_list_entry::GameListEntry;

/// 1:1 translation of com.fumbbl.ffb.GameList.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameList {
    pub entries: Vec<GameListEntry>,
}

impl GameList {
    pub fn new() -> Self { Self::default() }
    pub fn add(&mut self, entry: GameListEntry) { self.entries.push(entry); }
    pub fn get_entries(&self) -> &[GameListEntry] { &self.entries }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    /// Java `toJsonValue()` (:103-112): `{"gameListEntries": [...]}`.
    pub fn to_json_value(&self) -> serde_json::Value {
        let entries: Vec<serde_json::Value> = self.entries.iter().map(GameListEntry::to_json_value).collect();
        serde_json::json!({ "gameListEntries": entries })
    }

    /// Java `initFrom(source, jsonValue)` (:114-123).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let entries = json
            .get("gameListEntries")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().map(GameListEntry::from_json).collect())
            .unwrap_or_default();
        Self { entries }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GameList / GameListEntry toJsonValue: `gameListEntries`, each with Java's eight keys.
    #[test]
    fn the_game_list_writes_java_s_keys_and_reads_them_back() {
        let mut list = GameList::new();
        list.add(GameListEntry {
            game_id: 42, started: Some("2026-12-08T20:00:00.000".into()),
            team_home_id: Some("h".into()), team_home_name: Some("Reavers".into()), team_home_coach: Some("A".into()),
            team_away_id: Some("a".into()), team_away_name: None, team_away_coach: Some("B".into()),
        });
        let json = list.to_json_value();
        let e = &json["gameListEntries"][0];
        assert_eq!(e["gameId"], 42);
        assert_eq!(e["started"], "2026-12-08T20:00:00.000");
        assert_eq!(e["teamHomeName"], "Reavers");
        assert!(e.get("teamAwayName").is_some_and(|v| v.is_null()));
        assert_eq!(e.as_object().unwrap().len(), 8);
        assert_eq!(GameList::from_json(&json), list);
    }
}
