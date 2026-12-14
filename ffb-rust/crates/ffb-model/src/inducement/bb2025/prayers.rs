use std::collections::HashMap;

use crate::inducement::bb2025::prayer::Prayer;

/// BB2025 prayer roll table — 1:1 translation of Java bb2025/Prayers.
pub struct Prayers {
    all_prayers: HashMap<i32, Prayer>,
}

impl Prayers {
    /// The table of the data's revision (`loading_revision()`, the base when unset).
    pub fn new() -> Self {
        Self::new_at(crate::model::server_revision::loading_revision())
    }

    /// Java bb2025 `Prayers` at `revision`: roll 8 is BLESSING_OF_NUFFLE from §U1.5
    /// PRAYER_BLESSING_OF_NUFFLE on (44a4a49ff Prayers.java :15), BLESSED_STATUE_OF_NUFFLE before.
    pub fn new_at(revision: crate::model::server_revision::ServerRevision) -> Self {
        let mut all = HashMap::new();
        all.insert(1, Prayer::TREACHEROUS_TRAPDOOR);
        all.insert(2, Prayer::FRIENDS_WITH_THE_REF);
        all.insert(3, Prayer::STILETTO);
        all.insert(4, Prayer::IRON_MAN);
        all.insert(5, Prayer::KNUCKLE_DUSTERS);
        all.insert(6, Prayer::BAD_HABITS);
        all.insert(7, Prayer::GREASY_CLEATS);
        if revision.is_on(crate::model::server_revision::sw::PRAYER_BLESSING_OF_NUFFLE) {
            all.insert(8, Prayer::BLESSING_OF_NUFFLE);
        } else {
            all.insert(8, Prayer::BLESSED_STATUE_OF_NUFFLE);
        }
        all.insert(9, Prayer::MOLES_UNDER_THE_PITCH);
        all.insert(10, Prayer::PERFECT_PASSING);
        all.insert(11, Prayer::DAZZLING_CATCHING);
        all.insert(12, Prayer::FAN_INTERACTION);
        all.insert(13, Prayer::FOULING_FRENZY);
        all.insert(14, Prayer::THROW_A_ROCK);
        all.insert(15, Prayer::UNDER_SCRUTINY);
        all.insert(16, Prayer::INTENSIVE_TRAINING);

        Self { all_prayers: all }
    }

    pub fn get_all_prayers(&self) -> &HashMap<i32, Prayer> {
        &self.all_prayers
    }

    pub fn get_prayer(&self, roll: i32) -> Option<Prayer> {
        self.all_prayers.get(&roll).copied()
    }
}

impl Default for Prayers {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_prayers_has_16_entries() {
        let prayers = Prayers::new();
        assert_eq!(prayers.get_all_prayers().len(), 16);
    }

    #[test]
    fn test_roll_8_is_blessing_of_nuffle() {
        let prayers = Prayers::new();
        assert_eq!(prayers.get_prayer(8), Some(Prayer::BLESSED_STATUE_OF_NUFFLE));
    }

    /// 3.2.0 Prayers.java :15 `put(8, BLESSED_STATUE_OF_NUFFLE)`; 44a4a49ff :15
    /// `put(8, BLESSING_OF_NUFFLE)`.
    #[test]
    fn roll_8_follows_the_blessing_of_nuffle_switch() {
        use crate::model::server_revision::ServerRevision;
        assert_eq!(Prayers::new_at(ServerRevision::base()).get_prayer(8), Some(Prayer::BLESSED_STATUE_OF_NUFFLE));
        let up = Prayers::new_at(ServerRevision::at("0909").unwrap());
        assert_eq!(up.get_prayer(8), Some(Prayer::BLESSING_OF_NUFFLE));
        assert_eq!(up.get_prayer(8).unwrap().get_name(), "Blessing of Nuffle");
        assert_eq!(up.get_all_prayers().len(), 16);
    }
}
