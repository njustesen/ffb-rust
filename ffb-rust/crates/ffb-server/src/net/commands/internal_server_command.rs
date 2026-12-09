/// 1:1 translation of com.fumbbl.ffb.server.net.commands.InternalServerCommand.
/// Java abstract base class for all internal server commands.
pub trait InternalServerCommand {
    fn get_id(&self) -> &'static str;
    fn get_game_id(&self) -> i64;
    fn is_internal(&self) -> bool {
        true
    }

    /// Java `InternalServerCommand.toJsonValue` (:49-56): `netCommandId`, and `gameId` when it
    /// is above 0. A subclass adds its fields to this object (`super.toJsonValue()`).
    fn to_json_value(&self) -> serde_json::Value {
        base_json(self.get_id(), self.get_game_id())
    }
}

/// The base object of `InternalServerCommand.toJsonValue`.
pub fn base_json(id: &str, game_id: i64) -> serde_json::Value {
    let mut o = serde_json::Map::new();
    o.insert("netCommandId".into(), id.into());
    if game_id > 0 {
        o.insert("gameId".into(), game_id.into());
    }
    serde_json::Value::Object(o)
}

/// `super.toJsonValue()` plus the subclass's `(key, value)` pairs.
pub fn with_fields(id: &str, game_id: i64, fields: Vec<(&str, serde_json::Value)>) -> serde_json::Value {
    let mut json = base_json(id, game_id);
    if let serde_json::Value::Object(o) = &mut json {
        for (key, value) in fields {
            o.insert(key.to_string(), value);
        }
    }
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java InternalServerCommand.toJsonValue :51-54: no gameId key for a game id of 0.
    #[test]
    fn the_game_id_is_written_only_above_zero() {
        assert_eq!(base_json("internalServerSocketClosed", 0), serde_json::json!({"netCommandId": "internalServerSocketClosed"}));
        assert_eq!(base_json("internalServerCloseGame", 7)["gameId"], 7);
    }
}
