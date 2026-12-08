/// 1:1 translation of com.fumbbl.ffb.server.Talk: one chat line as FumbblRequestUploadTalk
/// posts it.
use crate::session_mode::SessionMode;

#[derive(Debug, Clone, PartialEq)]
pub struct Talk {
    pub talk: String,
    pub coach: String,
    pub session_mode: SessionMode,
    pub game_id: i64,
}

impl Talk {
    pub fn new(game_id: i64, coach: String, session_mode: SessionMode, talk: String) -> Self {
        Self { talk, coach, session_mode, game_id }
    }

    /// Java `toJsonValue()` (:26-33): talk, coach, sessionMode (its name), gameId.
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "talk": self.talk,
            "coach": self.coach,
            "sessionMode": self.session_mode.name(),
            "gameId": self.game_id,
        })
    }

    /// Java `initFrom(source, jsonValue)` (:35-42); `None` where `SessionMode.valueOf` throws.
    pub fn from_json(json: &serde_json::Value) -> Option<Self> {
        let s = |k: &str| json.get(k).and_then(|v| v.as_str()).map(str::to_string);
        Some(Self {
            talk: s("talk").unwrap_or_default(),
            coach: s("coach").unwrap_or_default(),
            session_mode: SessionMode::value_of(json.get("sessionMode")?.as_str()?)?,
            game_id: json.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talk.toJsonValue / initFrom (:26-42).
    #[test]
    fn a_talk_writes_java_s_four_keys_and_reads_them_back() {
        let talk = Talk::new(12, "Kalimar".into(), SessionMode::AWAY, "gg".into());
        let json = talk.to_json_value();
        assert_eq!(json, serde_json::json!({"talk": "gg", "coach": "Kalimar", "sessionMode": "AWAY", "gameId": 12}));
        assert_eq!(Talk::from_json(&json), Some(talk));
    }
}
