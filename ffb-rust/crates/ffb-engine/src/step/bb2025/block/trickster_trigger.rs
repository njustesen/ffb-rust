//! Upstream `com.fumbbl.ffb.server.step.bb2025.block.TricksterTrigger` (added by `3251a6f1f`,
//! n410, master 2026-12-12, unchanged to the head; §U1.5 TRICKSTER_GAZE). What the Trickster
//! player is targeted by; decides when [`StepTrickster`](super::StepTrickster) offers Trickster.

/// Java `TricksterTrigger` (TricksterTrigger.java:6-19).
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TricksterTrigger {
    /// A Block action or a Special action replacing a Block action, the block sequence handles
    /// the ball afterwards (:7-10). The default of a step without the parameter
    /// (StepTrickster.java:77).
    #[default]
    BLOCK,
    /// A Hypnotic Gaze, Trickster is only offered if the gaze is actually attempted (:11-14).
    HYPNOTIC_GAZE,
    /// A star player special rule like Black Ink, "Excuse Me, Are You a Zoat?" or Look Into My
    /// Eyes (:15-18).
    STAR_PLAYER_RULE,
}

impl TricksterTrigger {
    /// Java `name()`.
    pub fn name(self) -> &'static str {
        match self {
            TricksterTrigger::BLOCK => "BLOCK",
            TricksterTrigger::HYPNOTIC_GAZE => "HYPNOTIC_GAZE",
            TricksterTrigger::STAR_PLAYER_RULE => "STAR_PLAYER_RULE",
        }
    }

    /// Java `valueOf(name)`.
    pub fn value_of(name: &str) -> Option<Self> {
        match name {
            "BLOCK" => Some(TricksterTrigger::BLOCK),
            "HYPNOTIC_GAZE" => Some(TricksterTrigger::HYPNOTIC_GAZE),
            "STAR_PLAYER_RULE" => Some(TricksterTrigger::STAR_PLAYER_RULE),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TricksterTrigger.java:6-19: three values; `name()` / `valueOf` are inverse.
    #[test]
    fn names_round_trip() {
        for t in [TricksterTrigger::BLOCK, TricksterTrigger::HYPNOTIC_GAZE, TricksterTrigger::STAR_PLAYER_RULE] {
            assert_eq!(TricksterTrigger::value_of(t.name()), Some(t));
        }
        assert_eq!(TricksterTrigger::default(), TricksterTrigger::BLOCK);
    }
}
