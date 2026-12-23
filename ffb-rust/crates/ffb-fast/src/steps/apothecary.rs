//! `StepApothecary`: `ffb-engine/src/step/bb2025/shared/step_apothecary.rs`.
//!
//! Ported: the step without an injury result, which goes on and changes nothing; the
//! parameters it stores while it waits on the stack; and a result the fast core made
//! (`injury::Injury`: PRONE, STUNNED, or a KNOCKED OUT nobody can be asked about), which is
//! applied (`injury::apply`).
//!
//! Unported: a knock-out while the team has an apothecary or the Bretonnian Pastries (the
//! prompts), a poisoned player, a result `apply` does not hold (a knock-out with a Leader or
//! partner property in play, a stun of the other team in a bomb turn), and a result of
//! another kind (`Recv::Unknown`: casualties, regeneration).
//!
//! The result is stored when its mode is the step's (not consumed) and rests in a word the
//! engine's JSON has no field for, from INJURY_RESULT to `start` in the same run.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the apothecary
//! mode (discriminant + 1, 0 = none). `showReport` (default true) is kept in `Entry::phase` as
//! a "differs from the default" bit, next to the two poisoned flags the engine's JSON does not
//! write. Nothing is consumed.

use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey};
use crate::injury::{apply, knockout_reserve_on_offer, team_has_apothecary, Injury};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::KNOCKED_OUT;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::steady_footing::APOTHECARY_MODE_NAMES;
use crate::steps::{Field, FieldKind};

/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 0;
/// The injury result taken (`Injury::word`, 0 = none); 0 at every decision the fast core
/// plays (see `crate::injury`).
pub const RESULT: usize = 1;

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

/// `start` (`execute_step`): no injury result, the next step. With one (PRONE, STUNNED, or a
/// KNOCKED OUT without an apothecary to ask): no regeneration, no apothecary, the result is
/// applied.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let Some(injury) = Injury::of_word(e.p[RESULT]) else { return Flow::Next };
    // The poisoned flags belong to steps that are not ported.
    if e.phase & (PH_DEFENDER_POISONED | PH_ATTACKER_POISONED) != 0 {
        return Flow::Unported;
    }
    // A knock-out with an apothecary is the apothecary prompt; one with the Bretonnian
    // Pastries is their prompt.
    if injury.base == KNOCKED_OUT && (team_has_apothecary(&ctx.pos, injury.defender) || knockout_reserve_on_offer(&ctx.pos, injury)) {
        return Flow::Unported;
    }
    if apply(&mut ctx.pos, injury).is_err() {
        return Flow::Unported;
    }
    e.p[RESULT] = 0;
    Flow::Next
}

/// `set_parameter`; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ApothecaryMode => e.p[APOTHECARY_MODE] = p.v as i16 + 1,
        // Taken when the result's mode is the step's. Only a result the fast core made is
        // held.
        ParamKey::InjuryResult => {
            let Some(injury) = Injury::unpack(p.v) else { return Recv::Unknown };
            if mode_is(e, injury.mode) {
                e.p[RESULT] = injury.word();
            }
        }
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
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STUNNED};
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
    fn an_unknown_injury_result_stops_native_play() {
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::InjuryResult, 0), Recv::Unknown);
        assert_eq!(give(&mut Entry::new(StepId::Apothecary), ParamKey::InjuryResult, 0), Recv::Unknown);
    }

    fn result(base: u32) -> Injury {
        Injury { defender: 3, mode: ApothecaryMode::Attacker, base, armor_broken: base != PRONE }
    }

    fn fallen() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(PRONE));
        c
    }

    /// `set_parameter_injury_result_wrong_mode_ignored`: only the step of the result's mode
    /// takes it, and nothing is consumed.
    #[test]
    fn a_result_is_taken_by_the_step_of_its_mode() {
        let v = result(STUNNED).pack();
        let mut e = with_mode(ApothecaryMode::Defender);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::InjuryResult, v), Recv::Pass);
        assert_eq!(e, before);
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::InjuryResult, v), Recv::Pass);
        assert_eq!(Injury::of_word(e.p[RESULT]), Some(result(STUNNED)));
    }

    /// `prone_or_stunned_no_apothecary_applies_injury`: the state is the injury's, a stunned
    /// player of the playing team is inactive; a prone result leaves the prone player as he is.
    #[test]
    fn a_result_is_applied() {
        for (base, want) in [(PRONE, PState(PRONE | BIT_ACTIVE)), (STUNNED, PState(STUNNED))] {
            let mut c = fallen();
            c.pos.board.set_state(3, PState(PRONE | BIT_ACTIVE));
            let mut e = with_mode(ApothecaryMode::Attacker);
            give(&mut e, ParamKey::InjuryResult, result(base).pack());
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, with_mode(ApothecaryMode::Attacker));
            assert_eq!(c.pos.board.state(3), Some(want));
            assert_eq!(c.pos.board.coord(3), Coord::new(5, 5));
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// A knocked-out player goes to the box; with an apothecary or the pastries the coach is
    /// asked, which is not held.
    #[test]
    fn a_knock_out_goes_to_the_box_unless_someone_is_asked() {
        let ko = |c: &mut Ctx<SeededDice>| {
            let mut e = with_mode(ApothecaryMode::Attacker);
            give(&mut e, ParamKey::InjuryResult, result(KNOCKED_OUT).pack());
            let mut fx = Box::new(Fx::new());
            start(c, &mut e, &mut fx)
        };
        let mut c = fallen();
        assert_eq!(ko(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(KNOCKED_OUT)));
        assert_eq!(c.pos.board.coord(3), Coord::new(crate::geom::KO_HOME_X, 0));
        let mut c = fallen();
        c.pos.turn[0].apothecaries = 1;
        assert_eq!(ko(&mut c), Flow::Unported);
        let mut c = fallen();
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        assert_eq!(ko(&mut c), Flow::Unported);
        assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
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
