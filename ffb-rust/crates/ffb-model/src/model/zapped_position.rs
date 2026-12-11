use serde::{Deserialize, Serialize};
use crate::enums::SkillId;
use crate::model::skill_def::SkillWithValue;

/// Java: ZappedPosition — wraps a RosterPosition and provides fixed "frog" stats + skills.
/// Stat values are edition-specific (from GameMechanic.zappedPlayerStats()).
/// Skills are always: Dodge, NoHands (bb2025: NoBall), Titchy, Stunty, VeryLongLegs, Leap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZappedPosition {
    pub original_position_id: String,
    pub original_position_name: String,
    pub movement: i32,
    pub strength: i32,
    pub agility: i32,
    pub passing: i32,
    pub armour: i32,
}

impl ZappedPosition {
    pub fn new(
        original_position_id: String,
        original_position_name: String,
        movement: i32,
        strength: i32,
        agility: i32,
        passing: i32,
        armour: i32,
    ) -> Self {
        Self { original_position_id, original_position_name, movement, strength, agility, passing, armour }
    }

    /// BB2016 zapped stats: MA=5, ST=1, AG=4, PA=0, AV=4.
    pub fn new_bb2016(original_position_id: String, original_position_name: String) -> Self {
        Self::new(original_position_id, original_position_name, 5, 1, 4, 0, 4)
    }

    /// BB2020/BB2025 zapped stats: MA=5, ST=1, AG=2, PA=0, AV=5.
    pub fn new_bb2020(original_position_id: String, original_position_name: String) -> Self {
        Self::new(original_position_id, original_position_name, 5, 1, 2, 0, 5)
    }

    pub fn get_movement(&self) -> i32 { self.movement }
    pub fn get_strength(&self) -> i32 { self.strength }
    pub fn get_agility(&self) -> i32 { self.agility }
    pub fn get_passing(&self) -> i32 { self.passing }
    pub fn get_armour(&self) -> i32 { self.armour }
    pub fn get_id(&self) -> &str { &self.original_position_id }
    pub fn get_name(&self) -> &str { &self.original_position_name }
    pub fn get_race(&self) -> &str { "Transmogrified Frog" }
    pub fn get_shorthand(&self) -> &str { "zf" }

    /// Skill set for all zapped players (Java: ZappedPosition constructor :40-45). The second
    /// skill is factory.forProperty(preventHoldBall) (:41), the edition's only skill with that
    /// property: bb2016/bb2020 NoHands, bb2025 NoBall.
    pub fn get_skills_for(rules: crate::enums::Rules) -> Vec<SkillWithValue> {
        let prevent_hold_ball = match rules {
            crate::enums::Rules::Bb2025 => SkillId::NoBall,
            _ => SkillId::NoHands,
        };
        vec![
            SkillWithValue { skill_id: SkillId::Dodge, value: None },
            SkillWithValue { skill_id: prevent_hold_ball, value: None },
            SkillWithValue { skill_id: SkillId::Titchy, value: None },
            SkillWithValue { skill_id: SkillId::Stunty, value: None },
            SkillWithValue { skill_id: SkillId::VeryLongLegs, value: None },
            SkillWithValue { skill_id: SkillId::Leap, value: None },
        ]
    }
}

impl Default for ZappedPosition {
    fn default() -> Self {
        Self::new_bb2020(String::new(), String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java ZappedPosition :41 adds factory.forProperty(preventHoldBall): the edition's only
    /// skill with that property -- bb2016/bb2020 NoHands, bb2025 NoBall (1965012 command 1032).
    #[test]
    fn the_frog_gets_the_editions_prevent_hold_ball_skill() {
        use crate::enums::Rules;
        let ids = |r| ZappedPosition::get_skills_for(r).into_iter().map(|s| s.skill_id).collect::<Vec<_>>();
        assert!(ids(Rules::Bb2025).contains(&SkillId::NoBall));
        assert!(!ids(Rules::Bb2025).contains(&SkillId::NoHands));
        assert!(ids(Rules::Bb2020).contains(&SkillId::NoHands));
        assert!(ids(Rules::Bb2016).contains(&SkillId::NoHands));
    }

    #[test]
    fn delegates_id_to_original() {
        let pos = ZappedPosition::new_bb2016("lineman-id".into(), "Lineman".into());
        assert_eq!(pos.get_id(), "lineman-id");
    }

    #[test]
    fn delegates_name_to_original() {
        let pos = ZappedPosition::new_bb2016("p1".into(), "Snotling".into());
        assert_eq!(pos.get_name(), "Snotling");
    }
}
