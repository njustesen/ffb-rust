use crate::inducement::inducement_phase::InducementPhase;

/// 1:1 translation of com.fumbbl.ffb.factory.InducementPhaseFactory.
pub struct InducementPhaseFactory;

impl Default for InducementPhaseFactory {
    fn default() -> Self { Self }
}

const ALL: [InducementPhase; 8] = [
    InducementPhase::END_OF_OPPONENT_TURN,
    InducementPhase::END_OF_OWN_TURN,
    InducementPhase::START_OF_OWN_TURN,
    InducementPhase::AFTER_KICKOFF_TO_OPPONENT,
    InducementPhase::AFTER_INDUCEMENTS_PURCHASED,
    InducementPhase::BEFORE_KICKOFF_SCATTER,
    InducementPhase::END_OF_TURN_NOT_HALF,
    InducementPhase::BEFORE_SETUP,
];

impl InducementPhaseFactory {
    /// Java `forName` (:18-31): case-insensitive by name; the old name
    /// "afterKickoffToOpponentResolved" still reads as AFTER_KICKOFF_TO_OPPONENT.
    pub fn for_name(&self, name: &str) -> Option<InducementPhase> {
        if name.is_empty() {
            return None;
        }
        if let Some(phase) = ALL.iter().copied().find(|p| p.get_name().eq_ignore_ascii_case(name)) {
            return Some(phase);
        }
        // backwards compatibility (name change)
        (name == "afterKickoffToOpponentResolved").then_some(InducementPhase::AFTER_KICKOFF_TO_OPPONENT)
    }

    /// Java `getDescription(InducementPhase[])` (:33-46): "Play " and the descriptions joined
    /// with " or ".
    pub fn get_description(&self, phases: &[InducementPhase]) -> String {
        let parts: Vec<&str> = phases.iter().map(|p| p.get_description()).collect();
        format!("Play {}", parts.join(" or "))
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// InducementPhaseFactory.forName :18-31.
    #[test]
    fn for_name_ignores_case_and_reads_the_old_name() {
        let f = InducementPhaseFactory;
        assert_eq!(f.for_name("STARTOFOWNTURN"), Some(InducementPhase::START_OF_OWN_TURN));
        assert_eq!(f.for_name("afterKickoffToOpponentResolved"), Some(InducementPhase::AFTER_KICKOFF_TO_OPPONENT));
        assert_eq!(f.for_name(""), None);
        assert_eq!(f.for_name("nope"), None);
    }

    /// InducementPhaseFactory.getDescription :33-46.
    #[test]
    fn the_description_joins_the_phases_with_or() {
        let f = InducementPhaseFactory;
        assert_eq!(f.get_description(&[InducementPhase::END_OF_OWN_TURN, InducementPhase::BEFORE_SETUP]),
            "Play at end of own turn or before setting up");
    }
}
