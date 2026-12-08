use serde::{Deserialize, Serialize};
use crate::model::animation_type::AnimationType;
use crate::types::FieldCoordinate;
use crate::util::java_json as j;

/// 1:1 translation of com.fumbbl.ffb.model.Animation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Animation {
    pub animation_type: Option<AnimationType>,
    pub thrown_player_id: Option<String>,
    pub with_ball: bool,
    pub start_coordinate: Option<FieldCoordinate>,
    pub end_coordinate: Option<FieldCoordinate>,
    pub interceptor_coordinate: Option<FieldCoordinate>,
    /// Java `fCard`, by the card's name.
    pub card: Option<String>,
}

impl Animation {
    pub fn new() -> Self { Self::default() }

    /// Java `new Animation(AnimationType)`.
    pub fn of(animation_type: AnimationType) -> Self {
        Self { animation_type: Some(animation_type), ..Self::default() }
    }

    /// Java `new Animation(AnimationType, FieldCoordinate)`: the coordinate is the start.
    pub fn at(animation_type: AnimationType, coordinate: Option<FieldCoordinate>) -> Self {
        Self { animation_type: Some(animation_type), start_coordinate: coordinate, ..Self::default() }
    }

    /// Java `new Animation(AnimationType, FieldCoordinate start, FieldCoordinate end)`.
    pub fn between(animation_type: AnimationType, start: Option<FieldCoordinate>, end: Option<FieldCoordinate>) -> Self {
        Self { animation_type: Some(animation_type), start_coordinate: start, end_coordinate: end, ..Self::default() }
    }

    /// Java `new Animation(AnimationType, start, end, FieldCoordinate interceptor)`.
    pub fn intercepted(animation_type: AnimationType, start: Option<FieldCoordinate>, end: Option<FieldCoordinate>,
                       interceptor: Option<FieldCoordinate>) -> Self {
        Self { interceptor_coordinate: interceptor, ..Self::between(animation_type, start, end) }
    }

    /// Java `new Animation(AnimationType, start, end, String playerId)`.
    pub fn moving(animation_type: AnimationType, start: Option<FieldCoordinate>, end: Option<FieldCoordinate>,
                  player_id: Option<String>) -> Self {
        Self { thrown_player_id: player_id, ..Self::between(animation_type, start, end) }
    }

    /// Java `new Animation(start, end, thrownPlayerId, withBall)`: a THROW_TEAM_MATE.
    pub fn thrown(start: Option<FieldCoordinate>, end: Option<FieldCoordinate>, thrown_player_id: Option<String>,
                  with_ball: bool) -> Self {
        Self { thrown_player_id, with_ball, ..Self::between(AnimationType::THROW_TEAM_MATE, start, end) }
    }

    /// Java `new Animation(Card)`: a CARD animation.
    pub fn card(card: impl Into<String>) -> Self {
        Self { animation_type: Some(AnimationType::CARD), card: Some(card.into()), ..Self::default() }
    }

    pub fn with_type(mut self, t: AnimationType) -> Self {
        self.animation_type = Some(t);
        self
    }

    pub fn with_start(mut self, c: FieldCoordinate) -> Self {
        self.start_coordinate = Some(c);
        self
    }

    pub fn with_end(mut self, c: FieldCoordinate) -> Self {
        self.end_coordinate = Some(c);
        self
    }

    pub fn get_animation_type(&self) -> Option<AnimationType> { self.animation_type }
    pub fn get_thrown_player_id(&self) -> Option<&str> { self.thrown_player_id.as_deref() }
    pub fn is_with_ball(&self) -> bool { self.with_ball }
    pub fn get_start_coordinate(&self) -> Option<FieldCoordinate> { self.start_coordinate }
    pub fn get_end_coordinate(&self) -> Option<FieldCoordinate> { self.end_coordinate }
    pub fn get_interceptor_coordinate(&self) -> Option<FieldCoordinate> { self.interceptor_coordinate }
    pub fn get_card(&self) -> Option<&str> { self.card.as_deref() }

    /// Java `transform()`: the coordinates mirrored for the away coach.
    pub fn transform(&self) -> Self {
        Self {
            start_coordinate: self.start_coordinate.map(FieldCoordinate::transform),
            end_coordinate: self.end_coordinate.map(FieldCoordinate::transform),
            interceptor_coordinate: self.interceptor_coordinate.map(FieldCoordinate::transform),
            ..self.clone()
        }
    }

    /// Java `toJsonValue()` (:110-120): all seven keys, null when unset.
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::json!({
            "thrownPlayerId": self.thrown_player_id,
            "withBall": self.with_ball,
            "startCoordinate": j::field_coordinate_or_null(self.start_coordinate),
            "endCoordinate": j::field_coordinate_or_null(self.end_coordinate),
            "interceptorCoordinate": j::field_coordinate_or_null(self.interceptor_coordinate),
            "animationType": self.animation_type.map(|t| t.get_name()),
            "card": self.card,
        })
    }

    /// Java `initFrom(source, jsonValue)` (:122-132).
    pub fn from_json(json: &serde_json::Value) -> Self {
        let empty = serde_json::Map::new();
        let o = json.as_object().unwrap_or(&empty);
        let s = |k: &str| o.get(k).and_then(|v| v.as_str()).map(str::to_string);
        Self {
            thrown_player_id: s("thrownPlayerId"),
            with_ball: o.get("withBall").and_then(|v| v.as_bool()).unwrap_or(false),
            start_coordinate: j::get_field_coordinate(o, "startCoordinate").ok().flatten(),
            end_coordinate: j::get_field_coordinate(o, "endCoordinate").ok().flatten(),
            interceptor_coordinate: j::get_field_coordinate(o, "interceptorCoordinate").ok().flatten(),
            animation_type: s("animationType").and_then(|n| AnimationType::for_name(&n)),
            card: s("card"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Animation.toJsonValue / initFrom (:110-132), as a Java model sync carried it.
    #[test]
    fn a_java_animation_reads_and_writes_back_unchanged() {
        let java = serde_json::json!({"thrownPlayerId": null, "withBall": false, "startCoordinate": [2, 8],
            "endCoordinate": [18, 12], "interceptorCoordinate": null, "animationType": "kick", "card": null});
        let animation = Animation::from_json(&java);
        assert_eq!(animation.get_animation_type(), Some(AnimationType::KICK));
        assert_eq!(animation.get_end_coordinate(), Some(FieldCoordinate::new(18, 12)));
        assert_eq!(animation.to_json_value(), java);
        assert_eq!(animation.transform().get_start_coordinate(), Some(FieldCoordinate::new(2, 8).transform()));
    }
}
