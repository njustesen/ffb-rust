use crate::option::game_option_id::GameOptionId;

/// 1:1 translation of com.fumbbl.ffb.factory.GameOptionIdFactory.
pub struct GameOptionIdFactory;

impl Default for GameOptionIdFactory {
    fn default() -> Self { GameOptionIdFactory }
}

impl GameOptionIdFactory {
    /// Java `forName(String)` (GameOptionIdFactory.java:18-69): the id whose name matches,
    /// ignoring case, then the old FUMBBL names; null for anything else.
    pub fn for_name(&self, name: &str) -> Option<GameOptionId> {
        if name.is_empty() {
            return None;
        }
        if let Some(id) = GameOptionId::values().iter().find(|id| name.eq_ignore_ascii_case(id.get_name())) {
            return Some(*id);
        }
        // backwards compatibility (wrong Fumbbl option names)
        use GameOptionId as G;
        let legacy = [
            ("maxCards", G::MAX_NR_OF_CARDS),
            ("cardGold", G::FREE_CARD_CASH),
            ("freeInducementMoney", G::FREE_INDUCEMENT_CASH),
            ("wideZonePlayers", G::MAX_PLAYERS_IN_WIDE_ZONE),
            ("playersOnField", G::MAX_PLAYERS_ON_FIELD),
            ("playersOnLos", G::MIN_PLAYERS_ON_LOS),
            ("clawNoStack", G::CLAW_DOES_NOT_STACK),
            ("pilingOnNoStack", G::PILING_ON_DOES_NOT_STACK),
            ("pilingOnKoDouble", G::PILING_ON_TO_KO_ON_DOUBLE),
            ("sneakyAsFoul", G::SNEAKY_GIT_AS_FOUL_GUARD),
            ("sneakyBanToKo", G::SNEAKY_GIT_BAN_TO_KO),
            ("standFirmNoFall", G::STAND_FIRM_NO_DROP_ON_FAILED_DODGE),
            ("rightStuffCancelTackle", G::RIGHT_STUFF_CANCELS_TACKLE),
        ];
        legacy.iter().find(|(n, _)| name.eq_ignore_ascii_case(n)).map(|(_, id)| *id)
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GameOptionIdFactory.java:18-69.
    #[test]
    fn for_name_matches_ids_ignoring_case_and_the_old_names() {
        let f = GameOptionIdFactory::default();
        assert_eq!(f.for_name("PITCHURL"), Some(GameOptionId::PITCH_URL));
        assert_eq!(f.for_name("maxCards"), Some(GameOptionId::MAX_NR_OF_CARDS));
        assert_eq!(f.for_name("rightStuffCancelTackle"), Some(GameOptionId::RIGHT_STUFF_CANCELS_TACKLE));
        assert_eq!(f.for_name("someOption"), None);
        assert_eq!(f.for_name(""), None);
    }
}
