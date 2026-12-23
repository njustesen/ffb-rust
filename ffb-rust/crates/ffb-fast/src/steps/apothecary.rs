//! `StepApothecary`: `ffb-engine/src/step/bb2025/shared/step_apothecary.rs`.
//!
//! Ported: the step without an injury result, which goes on and changes nothing; and the
//! parameters it stores while it waits on the stack.
//!
//! Unported: everything with an injury result. The fast core holds none, so INJURY_RESULT is
//! `Recv::Unknown` (the engine takes it only when its apothecary mode is the step's, which the
//! value here cannot tell) and `start` never sees one.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the apothecary
//! mode (discriminant + 1, 0 = none). `showReport` (default true) is kept in `Entry::phase` as
//! a "differs from the default" bit, next to the two poisoned flags the engine's JSON does not
//! write. Nothing is consumed.

use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::steady_footing::APOTHECARY_MODE_NAMES;
use crate::steps::{Field, FieldKind};

/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 0;

/// `Entry::phase`: `showReport` is false.
pub const PH_HIDE_REPORT: u8 = 1 << 0;
/// `Entry::phase`: `defender_poisoned`.
pub const PH_DEFENDER_POISONED: u8 = 1 << 1;
/// `Entry::phase`: `attacker_poisoned`.
pub const PH_ATTACKER_POISONED: u8 = 1 << 2;

/// `showReport` is a known key whose value no payload word takes: it is listed first on the
/// word the next field overwrites (`FieldKind::NonEmpty` loads 0 for it).
pub const FIELDS: &[Field] = &[
    Field::new("showReport", APOTHECARY_MODE, FieldKind::NonEmpty, 0),
    Field::new("apothecaryMode", APOTHECARY_MODE, FieldKind::Names(APOTHECARY_MODE_NAMES), 0),
];
pub const UNSET: &[&str] = &["injuryResult", "apothecaryType"];

fn mode_is(e: &Entry, mode: ApothecaryMode) -> bool {
    e.p[APOTHECARY_MODE] == mode as i16 + 1
}

fn set_bit(e: &mut Entry, bit: u8, on: bool) {
    if on {
        e.phase |= bit;
    } else {
        e.phase &= !bit;
    }
}

/// `start` (`execute_step`): no injury result, the next step.
pub fn start<D: Dice>(_ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    Flow::Next
}

/// `set_parameter`; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ApothecaryMode => e.p[APOTHECARY_MODE] = p.v as i16 + 1,
        // An injury result is not held.
        ParamKey::InjuryResult => return Recv::Unknown,
        ParamKey::UsingPilingOn => {
            if mode_is(e, ApothecaryMode::Defender) && p.v == 0 {
                e.phase |= PH_HIDE_REPORT;
            }
        }
        ParamKey::DefenderPoisoned => set_bit(e, PH_DEFENDER_POISONED, p.v != 0),
        ParamKey::AttackerPoisoned => set_bit(e, PH_ATTACKER_POISONED, p.v != 0),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn with_mode(mode: ApothecaryMode) -> Entry {
        let mut e = Entry::new(StepId::Apothecary);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, mode as i32), Recv::Pass);
        assert_eq!(e.p[APOTHECARY_MODE], mode as i16 + 1);
        e
    }

    /// `no_injury_result_returns_next`.
    #[test]
    fn without_an_injury_result_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        for mut e in [Entry::new(StepId::Apothecary), with_mode(ApothecaryMode::Defender)] {
            let before = e;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, before);
            assert!(fx.pushed().is_empty());
        }
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn an_injury_result_stops_native_play() {
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::InjuryResult, 0), Recv::Unknown);
        assert_eq!(give(&mut Entry::new(StepId::Apothecary), ParamKey::InjuryResult, 0), Recv::Unknown);
    }

    /// USING_PILING_ON: `if (DEFENDER && !pilingOn) fShowReport = false`.
    #[test]
    fn no_piling_on_hides_the_defender_report() {
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 1), Recv::Pass);
        assert_eq!(e.phase, 0);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 0), Recv::Pass);
        assert_eq!(e.phase, PH_HIDE_REPORT);
        // Nothing shows it again.
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 1), Recv::Pass);
        assert_eq!(e.phase, PH_HIDE_REPORT);
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 0), Recv::Pass);
        assert_eq!(e.phase, 0);
    }

    /// The poisoned flags are stored whatever the mode; foreign keys leave the entry alone.
    #[test]
    fn the_poisoned_flags_are_stored() {
        let mut e = with_mode(ApothecaryMode::HitPlayer);
        assert_eq!(give(&mut e, ParamKey::DefenderPoisoned, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::AttackerPoisoned, 1), Recv::Pass);
        assert_eq!(e.phase, PH_DEFENDER_POISONED | PH_ATTACKER_POISONED);
        assert_eq!(give(&mut e, ParamKey::DefenderPoisoned, 0), Recv::Pass);
        assert_eq!(e.phase, PH_ATTACKER_POISONED);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
    }
}
