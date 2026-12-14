use serde::{Deserialize, Serialize};

pub use crate::model::injury_attribute::InjuryAttribute;

/// Serious injury outcomes — shared across BB2016/BB2020/BB2025.
/// BB2016 adds a different set vs BB2020; encoded here as a single enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SeriousInjuryKind {
    // BB2020/BB2025 injuries
    SeriouslyHurt,
    SeriousInjuryNi,
    HeadInjuryAv,
    SmashedKneeMa,
    BrokenArmPa,
    NeckInjuryAg,
    DislocatedHipAg,
    DislocatedShoulderSt,
    /// bb2025 `BROKEN_SHOULDER` (upstream `1c7a152b2`, `sw::BROKEN_SHOULDER`); not the bb2016
    /// stand-in [`SeriousInjuryKind::BrokenShoulder`].
    BrokenShoulderSt,
    Dead,

    // BB2016-only injuries (different table mapping)
    BrokenRibs,
    Groin,
    GougedEye,
    BrokenJaw,
    FracturedArm,
    FracturedLeg,
    SmashedHand,
    PinchedNerve,
    DamagedBack,
    SmashedKneeB2016,
    SmashedHip,
    SmashedAnkle,
    SeriousConcussion,
    FracturedSkull,
    BrokenNeck,
    BrokenCollarBone,
    Poisoned,
    ThighStrain,
    ThumbSprain,
    BrokenShoulder,
    ShatteredWrist,
    SmashedElbow,
    BrokenNose,
}

impl SeriousInjuryKind {
    /// Java `SeriousInjury.getName()` of the edition's enum (bb2025/bb2020 and bb2016
    /// `SeriousInjury.java`): the string `IJsonOption.SERIOUS_INJURY` writes and
    /// `SeriousInjuryFactory.forName` (:20-27) matches. `None` for a variant no Java enum has.
    pub fn java_name(self) -> Option<&'static str> {
        use SeriousInjuryKind as K;
        Some(match self {
            K::SeriouslyHurt => "Seriously Hurt (MNG)",
            K::SeriousInjuryNi => "Serious Injury (NI)",
            K::HeadInjuryAv => "Head Injury (-AV)",
            K::SmashedKneeMa => "Smashed Knee (-MA)",
            K::BrokenArmPa => "Broken Arm (-PA)",
            K::NeckInjuryAg => "Neck Injury (-AG)",
            K::DislocatedHipAg => "Dislocated Hip (-AG)",
            K::DislocatedShoulderSt => "Dislocated Shoulder (-ST)",
            K::BrokenShoulderSt => "Broken Shoulder (-ST)",
            K::Dead => "Dead (RIP)",
            K::BrokenRibs => "Broken Ribs (MNG)",
            K::Groin => "Groin Strain (MNG)",
            K::GougedEye => "Gouged Eye (MNG)",
            K::BrokenJaw => "Broken Jaw (MNG)",
            K::FracturedArm => "Fractured Arm (MNG)",
            K::FracturedLeg => "Fractured Leg (MNG)",
            K::SmashedHand => "Smashed Hand (MNG)",
            K::PinchedNerve => "Pinched Nerve (MNG)",
            K::DamagedBack => "Damaged Back (NI)",
            K::SmashedKneeB2016 => "Smashed Knee (NI)",
            K::SmashedHip => "Smashed Hip (-MA)",
            K::SmashedAnkle => "Smashed Ankle (-MA)",
            K::SeriousConcussion => "Serious Concussion (-AV)",
            K::FracturedSkull => "Fractured Skull (-AV)",
            K::BrokenNeck => "Broken Neck (-AG)",
            K::BrokenCollarBone => "Smashed Collar Bone (-ST)",
            K::Poisoned => "Poisoned (MNG)",
            _ => return None,
        })
    }

    /// Java `SeriousInjuryFactory.forName(name)` (:20-27): the variant whose `getName()` is
    /// `name`.
    pub fn from_java_name(name: &str) -> Option<Self> {
        use SeriousInjuryKind as K;
        [K::SeriouslyHurt, K::SeriousInjuryNi, K::HeadInjuryAv, K::SmashedKneeMa, K::BrokenArmPa,
         K::NeckInjuryAg, K::DislocatedHipAg, K::DislocatedShoulderSt, K::BrokenShoulderSt, K::Dead, K::BrokenRibs, K::Groin,
         K::GougedEye, K::BrokenJaw, K::FracturedArm, K::FracturedLeg, K::SmashedHand, K::PinchedNerve,
         K::DamagedBack, K::SmashedKneeB2016, K::SmashedHip, K::SmashedAnkle, K::SeriousConcussion,
         K::FracturedSkull, K::BrokenNeck, K::BrokenCollarBone, K::Poisoned]
            .into_iter()
            .find(|k| k.java_name() == Some(name))
    }

    /// Java: enum constant `.name()` used as the wire string by
    /// `JsonEnumWithNameOption` (`IJsonOption.SERIOUS_INJURY`). BB2020/BB2025's
    /// `SeriousInjury.java` and BB2016's `SeriousInjury.java` are separate Java
    /// enums; this consolidated Rust enum maps each variant to its source
    /// constant name. `SmashedKneeMa` (bb2020/bb2025 `SMASHED_KNEE`) and
    /// `SmashedKneeB2016` (bb2016 `SMASHED_KNEE`) share Java's declared text —
    /// only the enclosing (edition-specific) Java type disambiguates them, so
    /// `from_name` here resolves to `SmashedKneeMa` for that string.
    /// `ThighStrain`, `ThumbSprain`, `BrokenShoulder`, `ShatteredWrist`,
    /// `SmashedElbow`, `BrokenNose` have no confirmed Java source constant
    /// (not found in `bb2016/SeriousInjury.java`); their wire strings are a
    /// best-effort SCREAMING_SNAKE_CASE of the Rust variant name pending
    /// verification against the actual Java source.
    pub fn name(self) -> &'static str {
        match self {
            SeriousInjuryKind::SeriouslyHurt => "SERIOUSLY_HURT",
            SeriousInjuryKind::SeriousInjuryNi => "SERIOUS_INJURY",
            SeriousInjuryKind::HeadInjuryAv => "HEAD_INJURY",
            SeriousInjuryKind::SmashedKneeMa => "SMASHED_KNEE",
            SeriousInjuryKind::BrokenArmPa => "BROKEN_ARM",
            SeriousInjuryKind::NeckInjuryAg => "NECK_INJURY",
            SeriousInjuryKind::DislocatedHipAg => "DISLOCATED_HIP",
            SeriousInjuryKind::DislocatedShoulderSt => "DISLOCATED_SHOULDER",
            SeriousInjuryKind::BrokenShoulderSt => "BROKEN_SHOULDER",
            SeriousInjuryKind::Dead => "DEAD",
            SeriousInjuryKind::BrokenRibs => "BROKEN_RIBS",
            SeriousInjuryKind::Groin => "GROIN_STRAIN",
            SeriousInjuryKind::GougedEye => "GOUGED_EYE",
            SeriousInjuryKind::BrokenJaw => "BROKEN_JAW",
            SeriousInjuryKind::FracturedArm => "FRACTURED_ARM",
            SeriousInjuryKind::FracturedLeg => "FRACTURED_LEG",
            SeriousInjuryKind::SmashedHand => "SMASHED_HAND",
            SeriousInjuryKind::PinchedNerve => "PINCHED_NERVE",
            SeriousInjuryKind::DamagedBack => "DAMAGED_BACK",
            SeriousInjuryKind::SmashedKneeB2016 => "SMASHED_KNEE",
            SeriousInjuryKind::SmashedHip => "SMASHED_HIP",
            SeriousInjuryKind::SmashedAnkle => "SMASHED_ANKLE",
            SeriousInjuryKind::SeriousConcussion => "SERIOUS_CONCUSSION",
            SeriousInjuryKind::FracturedSkull => "FRACTURED_SKULL",
            SeriousInjuryKind::BrokenNeck => "BROKEN_NECK",
            SeriousInjuryKind::BrokenCollarBone => "SMASHED_COLLAR_BONE",
            SeriousInjuryKind::Poisoned => "POISONED",
            SeriousInjuryKind::ThighStrain => "THIGH_STRAIN",
            SeriousInjuryKind::ThumbSprain => "THUMB_SPRAIN",
            SeriousInjuryKind::BrokenShoulder => "BROKEN_SHOULDER",
            SeriousInjuryKind::ShatteredWrist => "SHATTERED_WRIST",
            SeriousInjuryKind::SmashedElbow => "SMASHED_ELBOW",
            SeriousInjuryKind::BrokenNose => "BROKEN_NOSE",
        }
    }

    /// Java: `SeriousInjury.valueOf(name)` via the appropriate edition factory.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "SERIOUSLY_HURT" => Some(SeriousInjuryKind::SeriouslyHurt),
            "SERIOUS_INJURY" => Some(SeriousInjuryKind::SeriousInjuryNi),
            "HEAD_INJURY" => Some(SeriousInjuryKind::HeadInjuryAv),
            "SMASHED_KNEE" => Some(SeriousInjuryKind::SmashedKneeMa),
            "BROKEN_ARM" => Some(SeriousInjuryKind::BrokenArmPa),
            "NECK_INJURY" => Some(SeriousInjuryKind::NeckInjuryAg),
            "DISLOCATED_HIP" => Some(SeriousInjuryKind::DislocatedHipAg),
            "DISLOCATED_SHOULDER" => Some(SeriousInjuryKind::DislocatedShoulderSt),
            "DEAD" => Some(SeriousInjuryKind::Dead),
            "BROKEN_RIBS" => Some(SeriousInjuryKind::BrokenRibs),
            "GROIN_STRAIN" => Some(SeriousInjuryKind::Groin),
            "GOUGED_EYE" => Some(SeriousInjuryKind::GougedEye),
            "BROKEN_JAW" => Some(SeriousInjuryKind::BrokenJaw),
            "FRACTURED_ARM" => Some(SeriousInjuryKind::FracturedArm),
            "FRACTURED_LEG" => Some(SeriousInjuryKind::FracturedLeg),
            "SMASHED_HAND" => Some(SeriousInjuryKind::SmashedHand),
            "PINCHED_NERVE" => Some(SeriousInjuryKind::PinchedNerve),
            "DAMAGED_BACK" => Some(SeriousInjuryKind::DamagedBack),
            "SMASHED_HIP" => Some(SeriousInjuryKind::SmashedHip),
            "SMASHED_ANKLE" => Some(SeriousInjuryKind::SmashedAnkle),
            "SERIOUS_CONCUSSION" => Some(SeriousInjuryKind::SeriousConcussion),
            "FRACTURED_SKULL" => Some(SeriousInjuryKind::FracturedSkull),
            "BROKEN_NECK" => Some(SeriousInjuryKind::BrokenNeck),
            "SMASHED_COLLAR_BONE" => Some(SeriousInjuryKind::BrokenCollarBone),
            "POISONED" => Some(SeriousInjuryKind::Poisoned),
            "THIGH_STRAIN" => Some(SeriousInjuryKind::ThighStrain),
            "THUMB_SPRAIN" => Some(SeriousInjuryKind::ThumbSprain),
            "BROKEN_SHOULDER" => Some(SeriousInjuryKind::BrokenShoulder),
            "SHATTERED_WRIST" => Some(SeriousInjuryKind::ShatteredWrist),
            "SMASHED_ELBOW" => Some(SeriousInjuryKind::SmashedElbow),
            "BROKEN_NOSE" => Some(SeriousInjuryKind::BrokenNose),
            _ => None,
        }
    }

    pub fn is_dead(self) -> bool {
        self == SeriousInjuryKind::Dead
    }

    pub fn injury_attribute(self) -> Option<InjuryAttribute> {
        match self {
            SeriousInjuryKind::HeadInjuryAv => Some(InjuryAttribute::AV),
            SeriousInjuryKind::SmashedKneeMa => Some(InjuryAttribute::MA),
            SeriousInjuryKind::SmashedKneeB2016 => Some(InjuryAttribute::NI),
            SeriousInjuryKind::BrokenArmPa => Some(InjuryAttribute::PA),
            SeriousInjuryKind::NeckInjuryAg
            | SeriousInjuryKind::DislocatedHipAg
            | SeriousInjuryKind::BrokenNeck => Some(InjuryAttribute::AG),
            SeriousInjuryKind::DislocatedShoulderSt | SeriousInjuryKind::BrokenShoulderSt => {
                Some(InjuryAttribute::ST)
            }
            SeriousInjuryKind::SeriousInjuryNi => Some(InjuryAttribute::NI),
            SeriousInjuryKind::BrokenCollarBone
            | SeriousInjuryKind::SmashedElbow
            | SeriousInjuryKind::ShatteredWrist
            | SeriousInjuryKind::BrokenShoulder => Some(InjuryAttribute::ST),
            SeriousInjuryKind::SmashedHip
            | SeriousInjuryKind::SmashedAnkle
            | SeriousInjuryKind::ThighStrain
            | SeriousInjuryKind::ThumbSprain => Some(InjuryAttribute::MA),
            SeriousInjuryKind::SeriousConcussion | SeriousInjuryKind::FracturedSkull => {
                Some(InjuryAttribute::AV)
            }
            SeriousInjuryKind::DamagedBack => Some(InjuryAttribute::NI),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injury_attribute_round_trip() {
        let attrs = [
            InjuryAttribute::MA,
            InjuryAttribute::ST,
            InjuryAttribute::AG,
            InjuryAttribute::AV,
            InjuryAttribute::NI,
            InjuryAttribute::PA,
        ];
        for a in &attrs {
            assert_eq!(InjuryAttribute::for_name(a.get_name()), Some(*a));
        }
    }

    #[test]
    fn injury_attribute_strips_sign() {
        assert_eq!(InjuryAttribute::for_name("-MA"), Some(InjuryAttribute::MA));
        assert_eq!(InjuryAttribute::for_name("+AV"), Some(InjuryAttribute::AV));
    }

    #[test]
    fn bb2020_dead_is_dead() {
        assert!(SeriousInjuryKind::Dead.is_dead());
    }

    #[test]
    fn bb2020_seriously_hurt_is_not_dead() {
        assert!(!SeriousInjuryKind::SeriouslyHurt.is_dead());
    }

    #[test]
    fn bb2020_head_injury_reduces_av() {
        assert_eq!(SeriousInjuryKind::HeadInjuryAv.injury_attribute(), Some(InjuryAttribute::AV));
    }

    #[test]
    fn bb2020_smashed_knee_reduces_ma() {
        assert_eq!(SeriousInjuryKind::SmashedKneeMa.injury_attribute(), Some(InjuryAttribute::MA));
    }

    #[test]
    fn bb2020_broken_arm_reduces_pa() {
        assert_eq!(SeriousInjuryKind::BrokenArmPa.injury_attribute(), Some(InjuryAttribute::PA));
    }

    #[test]
    fn bb2020_neck_injury_reduces_ag() {
        assert_eq!(SeriousInjuryKind::NeckInjuryAg.injury_attribute(), Some(InjuryAttribute::AG));
    }

    #[test]
    fn bb2020_dislocated_hip_reduces_ag() {
        assert_eq!(SeriousInjuryKind::DislocatedHipAg.injury_attribute(), Some(InjuryAttribute::AG));
    }

    #[test]
    fn bb2020_dislocated_shoulder_reduces_st() {
        assert_eq!(SeriousInjuryKind::DislocatedShoulderSt.injury_attribute(), Some(InjuryAttribute::ST));
    }

    #[test]
    fn bb2020_seriously_hurt_has_no_injury_attribute() {
        assert_eq!(SeriousInjuryKind::SeriouslyHurt.injury_attribute(), None);
    }

    #[test]
    fn bb2020_all_serious_injuries_have_name() {
        // Java bb2020 SeriousInjury values, mapped to their consolidated Rust variants.
        let bb2020 = [
            SeriousInjuryKind::SeriouslyHurt,
            SeriousInjuryKind::SeriousInjuryNi,
            SeriousInjuryKind::HeadInjuryAv,
            SeriousInjuryKind::SmashedKneeMa,
            SeriousInjuryKind::BrokenArmPa,
            SeriousInjuryKind::NeckInjuryAg,
            SeriousInjuryKind::DislocatedShoulderSt,
            SeriousInjuryKind::Dead,
        ];
        for si in bb2020 {
            assert!(!si.name().is_empty(), "All BB2020 SeriousInjury values must have a name");
        }
    }

    #[test]
    fn bb2016_dead_is_dead() {
        assert!(SeriousInjuryKind::Dead.is_dead());
    }

    #[test]
    fn bb2016_broken_ribs_is_mng_not_dead() {
        assert!(!SeriousInjuryKind::BrokenRibs.is_dead());
        assert_eq!(SeriousInjuryKind::BrokenRibs.injury_attribute(), None);
    }

    #[test]
    fn bb2016_smashed_knee_is_niggling_injury() {
        assert_eq!(SeriousInjuryKind::SmashedKneeB2016.injury_attribute(), Some(InjuryAttribute::NI));
    }

    #[test]
    fn bb2016_broken_neck_reduces_ag() {
        assert_eq!(SeriousInjuryKind::BrokenNeck.injury_attribute(), Some(InjuryAttribute::AG));
    }

    #[test]
    fn bb2016_smashed_collar_bone_reduces_st() {
        assert_eq!(SeriousInjuryKind::BrokenCollarBone.injury_attribute(), Some(InjuryAttribute::ST));
    }

    #[test]
    fn bb2016_smashed_hip_reduces_ma() {
        assert_eq!(SeriousInjuryKind::SmashedHip.injury_attribute(), Some(InjuryAttribute::MA));
    }

    #[test]
    fn bb2016_all_serious_injuries_have_name() {
        // Java bb2016 SeriousInjury values, mapped to their consolidated Rust variants.
        let bb2016 = [
            SeriousInjuryKind::BrokenRibs,
            SeriousInjuryKind::Groin,
            SeriousInjuryKind::GougedEye,
            SeriousInjuryKind::BrokenJaw,
            SeriousInjuryKind::FracturedArm,
            SeriousInjuryKind::FracturedLeg,
            SeriousInjuryKind::SmashedHand,
            SeriousInjuryKind::PinchedNerve,
            SeriousInjuryKind::DamagedBack,
            SeriousInjuryKind::SmashedKneeB2016,
            SeriousInjuryKind::SmashedHip,
            SeriousInjuryKind::SmashedAnkle,
            SeriousInjuryKind::SeriousConcussion,
            SeriousInjuryKind::FracturedSkull,
            SeriousInjuryKind::BrokenNeck,
            SeriousInjuryKind::BrokenCollarBone,
            SeriousInjuryKind::Dead,
            SeriousInjuryKind::Poisoned,
        ];
        for si in bb2016 {
            assert!(!si.name().is_empty(), "All BB2016 SeriousInjury values must have a name");
        }
    }
}
