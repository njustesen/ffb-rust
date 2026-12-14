use crate::model::injury_attribute::InjuryAttribute;
use crate::model::serious_injury::SeriousInjury as ISeriousInjury;

/// 1:1 translation of com.fumbbl.ffb.bb2025.SeriousInjury.
#[allow(non_camel_case_types, clippy::upper_case_acronyms)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeriousInjury {
    SERIOUSLY_HURT,
    SERIOUS_INJURY,
    HEAD_INJURY,
    SMASHED_KNEE,
    BROKEN_ARM,
    DISLOCATED_HIP,
    /// Upstream `1c7a152b2` (master 11-15, PR #364; `bb2025/SeriousInjury.java` 1121 :21-23):
    /// not a 3.2.0 constant; the factory lists it only from `sw::BROKEN_SHOULDER` on.
    BROKEN_SHOULDER,
    DISLOCATED_SHOULDER,
    DEAD,
}

impl ISeriousInjury for SeriousInjury {
    fn get_name(&self) -> &str {
        match self {
            SeriousInjury::SERIOUSLY_HURT => "Seriously Hurt (MNG)",
            SeriousInjury::SERIOUS_INJURY => "Serious Injury (NI)",
            SeriousInjury::HEAD_INJURY => "Head Injury (-AV)",
            SeriousInjury::SMASHED_KNEE => "Smashed Knee (-MA)",
            SeriousInjury::BROKEN_ARM => "Broken Arm (-PA)",
            SeriousInjury::DISLOCATED_HIP => "Dislocated Hip (-AG)",
            SeriousInjury::BROKEN_SHOULDER => "Broken Shoulder (-ST)",
            SeriousInjury::DISLOCATED_SHOULDER => "Dislocated Shoulder (-ST)",
            SeriousInjury::DEAD => "Dead (RIP)",
        }
    }

    fn get_button_text(&self) -> &str {
        match self {
            SeriousInjury::SERIOUSLY_HURT => "Seriously Hurt (Miss next game)",
            SeriousInjury::SERIOUS_INJURY => "Serious Injury (Niggling Injury)",
            SeriousInjury::HEAD_INJURY => "Head Injury (-1 AV)",
            SeriousInjury::SMASHED_KNEE => "Smashed Knee (-1 MA)",
            SeriousInjury::BROKEN_ARM => "Broken Arm (-1 PA)",
            SeriousInjury::DISLOCATED_HIP => "Dislocated Hip (-1 AG)",
            SeriousInjury::BROKEN_SHOULDER => "Broken Shoulder (-1 ST)",
            SeriousInjury::DISLOCATED_SHOULDER => "Dislocated Shoulder (-1 ST)",
            SeriousInjury::DEAD => "Dead (RIP)",
        }
    }

    fn get_description(&self) -> &str {
        match self {
            SeriousInjury::SERIOUSLY_HURT => "is seriously hurt (Miss next game)",
            SeriousInjury::SERIOUS_INJURY => "is seriously injured (Niggling Injury)",
            SeriousInjury::HEAD_INJURY => "suffered a head injury (-1 AV)",
            SeriousInjury::SMASHED_KNEE => "suffered a smashed knee (-1 MA)",
            SeriousInjury::BROKEN_ARM => "suffered a broken arm (-1 PA)",
            SeriousInjury::DISLOCATED_HIP => "suffered a dislocated hip (-1 AG)",
            SeriousInjury::BROKEN_SHOULDER => "suffered a broken shoulder (-1 ST)",
            SeriousInjury::DISLOCATED_SHOULDER => "suffered a dislocated shoulder (-1 ST)",
            SeriousInjury::DEAD => "is dead",
        }
    }

    fn get_recovery(&self) -> &str {
        match self {
            SeriousInjury::SERIOUSLY_HURT => "has been seriously hurt in the previous game (Miss Next Game)",
            SeriousInjury::SERIOUS_INJURY => "has been seriously injured in the previous game (Niggling Injury)",
            SeriousInjury::HEAD_INJURY => "is recovering from a head injury (-1 AV)",
            SeriousInjury::SMASHED_KNEE => "is recovering from a smashed knee (-1 MA)",
            SeriousInjury::BROKEN_ARM => "is recovering from a broken arm (-1 PA)",
            SeriousInjury::DISLOCATED_HIP => "is recovering from a dislocated hip (-1 AG)",
            SeriousInjury::BROKEN_SHOULDER => "is recovering from a broken shoulder (-1 ST)",
            SeriousInjury::DISLOCATED_SHOULDER => "is recovering from a dislocated shoulder (-1 ST)",
            SeriousInjury::DEAD => "is dead",
        }
    }

    fn get_injury_attribute(&self) -> Option<InjuryAttribute> {
        match self {
            SeriousInjury::SERIOUS_INJURY => Some(InjuryAttribute::NI),
            SeriousInjury::HEAD_INJURY => Some(InjuryAttribute::AV),
            SeriousInjury::SMASHED_KNEE => Some(InjuryAttribute::MA),
            SeriousInjury::BROKEN_ARM => Some(InjuryAttribute::PA),
            SeriousInjury::DISLOCATED_HIP => Some(InjuryAttribute::AG),
            SeriousInjury::BROKEN_SHOULDER | SeriousInjury::DISLOCATED_SHOULDER => Some(InjuryAttribute::ST),
            _ => None,
        }
    }

    fn is_dead(&self) -> bool {
        *self == SeriousInjury::DEAD
    }

    fn is_poison(&self) -> bool {
        false
    }

    fn show_si_roll(&self) -> bool {
        matches!(
            self,
            SeriousInjury::HEAD_INJURY
                | SeriousInjury::SMASHED_KNEE
                | SeriousInjury::BROKEN_ARM
                | SeriousInjury::DISLOCATED_HIP
                | SeriousInjury::BROKEN_SHOULDER
                | SeriousInjury::DISLOCATED_SHOULDER
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_is_dead() {
        assert!(SeriousInjury::DEAD.is_dead());
    }

    #[test]
    fn seriously_hurt_is_not_dead() {
        assert!(!SeriousInjury::SERIOUSLY_HURT.is_dead());
    }

    #[test]
    fn dislocated_hip_has_ag_attribute() {
        assert_eq!(SeriousInjury::DISLOCATED_HIP.get_injury_attribute(), Some(InjuryAttribute::AG));
    }

    #[test]
    fn seriously_hurt_has_no_attribute() {
        assert_eq!(SeriousInjury::SERIOUSLY_HURT.get_injury_attribute(), None);
    }

    #[test]
    fn dead_name_contains_rip() {
        assert!(SeriousInjury::DEAD.get_name().contains("RIP"));
    }
}
