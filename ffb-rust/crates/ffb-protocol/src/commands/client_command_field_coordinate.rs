/// 1:1 translation of ClientCommandFieldCoordinate (Java field: fieldCoordinate).
use ffb_model::enums::NetCommandId;
use ffb_model::types::FieldCoordinate;
use crate::commands::client_command::ClientCommand;
use crate::net_command::NetCommand;

#[derive(Debug, Clone, Default)]
pub struct ClientCommandFieldCoordinate {
    /// Java: base-class `ClientCommand.fEntropy`.
    pub entropy: Option<u8>,
    pub field_coordinate: Option<FieldCoordinate>,
}

impl ClientCommandFieldCoordinate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_coordinate(c: FieldCoordinate) -> Self {
        Self { entropy: None, field_coordinate: Some(c) }
    }

    pub fn get_field_coordinate(&self) -> Option<FieldCoordinate> {
        self.field_coordinate
    }

    /// Java: `ClientCommandFieldCoordinate.toJsonValue()`: `FIELD_COORDINATE.addTo(json,
    /// fieldCoordinate.toJsonValue())`, i.e. the coordinate's OWN codec, an object
    /// `{"x": .., "y": ..}` (`FieldCoordinate.java:271-276`), not the `[x, y]` array the option
    /// writes for a FieldCoordinate.
    pub fn to_json_value(&self) -> serde_json::Value {
        let base = ClientCommand { entropy: self.entropy };
        let mut map = base.base_json_fields(self.get_id());
        if let Some(fc) = self.field_coordinate {
            map.insert("fieldCoordinate".to_string(), serde_json::json!({"x": fc.x, "y": fc.y}));
        }
        serde_json::Value::Object(map)
    }

    /// Java: `ClientCommandFieldCoordinate.initFrom(source, jsonValue)`:
    /// `new FieldCoordinate().initFrom(FIELD_COORDINATE.getFrom(..))`, which reads the `x` / `y`
    /// keys (`FieldCoordinate.java:263-268`). The array form is still accepted.
    pub fn from_json(json: &serde_json::Value) -> Self {
        let base = ClientCommand::base_from_json(json);
        let field_coordinate = json.get("fieldCoordinate").and_then(|v| match v {
            serde_json::Value::Object(o) => Some(FieldCoordinate::new(
                o.get("x").and_then(|x| x.as_i64())? as i32,
                o.get("y").and_then(|y| y.as_i64())? as i32,
            )),
            other => FieldCoordinate::from_json(other),
        });
        Self { entropy: base.entropy, field_coordinate }
    }
}

impl NetCommand for ClientCommandFieldCoordinate {
    fn get_id(&self) -> NetCommandId {
        NetCommandId::ClientFieldCoordinate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::types::FieldCoordinate;

    #[test]
    fn default_has_no_coordinate() {
        let cmd = ClientCommandFieldCoordinate::new();
        assert!(cmd.get_field_coordinate().is_none());
    }

    #[test]
    fn with_coordinate_stores_value() {
        let coord = FieldCoordinate::new(3, 5);
        let cmd = ClientCommandFieldCoordinate::with_coordinate(coord);
        assert_eq!(cmd.get_field_coordinate(), Some(FieldCoordinate::new(3, 5)));
    }

    #[test]
    fn get_id_is_client_field_coordinate() {
        assert_eq!(ClientCommandFieldCoordinate::new().get_id(), NetCommandId::ClientFieldCoordinate);
    }

    #[test]
    fn to_json_value_has_net_command_id_and_coordinate() {
        let cmd = ClientCommandFieldCoordinate::with_coordinate(FieldCoordinate::new(4, 8));
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "clientFieldCoordinate");
        assert_eq!(json["fieldCoordinate"], serde_json::json!({"x": 4, "y": 8}));
    }

    /// Java FieldCoordinate.initFrom (:263-268): the GUI's `{"x", "y"}` object is read.
    #[test]
    fn the_java_object_form_is_read() {
        let json = serde_json::json!({"netCommandId": "clientFieldCoordinate", "fieldCoordinate": {"x": 4, "y": 5}});
        assert_eq!(ClientCommandFieldCoordinate::from_json(&json).field_coordinate, Some(FieldCoordinate::new(4, 5)));
    }

    #[test]
    fn round_trip_with_coordinate_and_entropy() {
        let mut cmd = ClientCommandFieldCoordinate::with_coordinate(FieldCoordinate::new(1, 2));
        cmd.entropy = Some(11);
        let json = cmd.to_json_value();
        let restored = ClientCommandFieldCoordinate::from_json(&json);
        assert_eq!(restored.entropy, Some(11));
        assert_eq!(restored.field_coordinate, Some(FieldCoordinate::new(1, 2)));
    }

    #[test]
    fn round_trip_with_no_coordinate() {
        let cmd = ClientCommandFieldCoordinate::new();
        let json = cmd.to_json_value();
        let restored = ClientCommandFieldCoordinate::from_json(&json);
        assert!(restored.field_coordinate.is_none());
    }
}
