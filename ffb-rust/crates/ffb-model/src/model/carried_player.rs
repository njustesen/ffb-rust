//! 1:1 translation of upstream `com.fumbbl.ffb.server.model.CarriedPlayer` (after 3.2.0; §U1.5
//! switch ILL_CARRY_YOU, oracle 0909), plus its `CarriedPlayerCoordinateObserver`.
//!
//! Rust placement: Java keeps the carried player in the server's `ActiveEffects` (reached through
//! `GameState.get/set/clearCarriedPlayer`) and moves `carrierCoordinate` from a bb2025
//! `ConditionalModelChangeObserver` that watches the acting player's FIELD_MODEL_SET_PLAYER_COORDINATE
//! and FIELD_MODEL_REMOVE_PLAYER changes. The Rust engine keeps the Java `GameState` fields on
//! `Game`, and the field model cannot see the acting player, so the record sits on `FieldModel`
//! and remembers the carrier's id (the acting player at pick-up; the carry ends in the same
//! activation's EndPlayerAction, so it is the acting player for the record's whole life) for
//! `FieldModel::set_player_coordinate` to run the observer inline, as the chomp observer does.
use serde::{Deserialize, Serialize};

use crate::enums::PlayerState;
use crate::types::FieldCoordinate;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedPlayer {
    /// Java: playerId
    pub player_id: String,
    /// Java: oldState
    pub old_state: PlayerState,
    /// Java: oldCoordinate
    pub old_coordinate: Option<FieldCoordinate>,
    /// Java: hasBall
    pub has_ball: bool,
    /// Java: carrierCoordinate
    pub carrier_coordinate: Option<FieldCoordinate>,
    /// Rust placement (see the module doc): the acting player the observer watches.
    pub carrier_id: String,
}

impl CarriedPlayer {
    pub fn new(
        player_id: String,
        old_state: PlayerState,
        old_coordinate: Option<FieldCoordinate>,
        has_ball: bool,
        carrier_coordinate: Option<FieldCoordinate>,
        carrier_id: String,
    ) -> Self {
        Self { player_id, old_state, old_coordinate, has_ball, carrier_coordinate, carrier_id }
    }

    pub fn get_player_id(&self) -> &str {
        &self.player_id
    }

    pub fn get_old_state(&self) -> PlayerState {
        self.old_state
    }

    pub fn get_old_coordinate(&self) -> Option<FieldCoordinate> {
        self.old_coordinate
    }

    pub fn has_ball(&self) -> bool {
        self.has_ball
    }

    pub fn get_carrier_coordinate(&self) -> Option<FieldCoordinate> {
        self.carrier_coordinate
    }

    pub fn set_carrier_coordinate(&mut self, carrier_coordinate: Option<FieldCoordinate>) {
        self.carrier_coordinate = carrier_coordinate;
    }

    /// Java `CarriedPlayerCoordinateObserver.next` (0909 :14-36) for a coordinate change of
    /// `player_id`: the acting player's (= carrier's) new non-box coordinate becomes the carrier
    /// coordinate; anything else is ignored.
    pub fn observe_coordinate(&mut self, player_id: &str, coordinate: Option<FieldCoordinate>) {
        if player_id.is_empty() || player_id != self.carrier_id {
            return;
        }
        if let Some(c) = coordinate {
            if !c.is_box_coordinate() {
                self.carrier_coordinate = Some(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::PS_STANDING;

    fn carried() -> CarriedPlayer {
        CarriedPlayer::new("p2".into(), PlayerState::new(PS_STANDING), Some(FieldCoordinate::new(5, 5)), false,
            Some(FieldCoordinate::new(6, 5)), "p1".into())
    }

    /// CarriedPlayerCoordinateObserver.java:26-31 (0909): the acting player's coordinate change
    /// moves the carrier coordinate.
    #[test]
    fn carrier_move_updates_carrier_coordinate() {
        let mut c = carried();
        c.observe_coordinate("p1", Some(FieldCoordinate::new(7, 5)));
        assert_eq!(c.get_carrier_coordinate(), Some(FieldCoordinate::new(7, 5)));
    }

    /// CarriedPlayerCoordinateObserver.java:22 (0909): another player's change is ignored.
    #[test]
    fn other_player_move_is_ignored() {
        let mut c = carried();
        c.observe_coordinate("p3", Some(FieldCoordinate::new(7, 5)));
        assert_eq!(c.get_carrier_coordinate(), Some(FieldCoordinate::new(6, 5)));
    }

    /// CarriedPlayerCoordinateObserver.java:29 (0909): a box coordinate (carrier knocked out or
    /// into the crowd) keeps the last field square.
    #[test]
    fn box_coordinate_is_ignored() {
        let mut c = carried();
        c.observe_coordinate("p1", Some(FieldCoordinate::new(-1, 3)));
        assert_eq!(c.get_carrier_coordinate(), Some(FieldCoordinate::new(6, 5)));
    }
}
