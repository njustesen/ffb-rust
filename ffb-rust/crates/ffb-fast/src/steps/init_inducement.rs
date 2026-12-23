//! bb2025 `StepInitInducement`: `ffb-engine/src/step/bb2025/inducements/step_init_inducement.rs`,
//! and the generator of its sequence, `ffb-engine/src/step/generator/common/inducement.rs`
//! ([`inducement`]).
//!
//! Ported: a step without a phase; the window of a phase that offers nothing without a look at
//! the inducement set (every phase but the three below, and the two end-of-turn phases after a
//! touchdown): END_INDUCEMENT_PHASE(true), HOME_TEAM and INDUCEMENT_PHASE are published.
//! Unported: END_OF_OWN_TURN and END_OF_OPPONENT_TURN without a touchdown and START_OF_OWN_TURN,
//! right after their state changes, because the inducement set is not held ([`useable`]); the
//! use-inducement prompt and its answer; a step that holds a chosen inducement type.
//!
//! Payload: the phase as discriminant + 1 (0 = none, the engine step's default), the home team.

use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey, StepId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::seq::Seq;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::end_turn::{check_touchdown, set_turn_mode};
use crate::steps::{Field, FieldKind};

/// `ffb_model::enums::InducementPhase`, in the engine's order: the value of an
/// INDUCEMENT_PHASE parameter (`steps::NONE` for none).
pub mod phase {
    pub const END_OF_OPPONENT_TURN: i16 = 0;
    pub const END_OF_OWN_TURN: i16 = 1;
    pub const START_OF_OWN_TURN: i16 = 2;
    pub const AFTER_KICKOFF_TO_OPPONENT: i16 = 3;
    pub const AFTER_INDUCEMENTS_PURCHASED: i16 = 4;
    pub const BEFORE_KICKOFF_SCATTER: i16 = 5;
    pub const END_OF_TURN_NOT_HALF: i16 = 6;
    pub const BEFORE_SETUP: i16 = 7;
}

/// `InducementPhase::name` by payload value (discriminant + 1; 0 = none).
pub const PHASE_NAMES: &[&str] = &[
    "",
    "endOfOpponentTurn",
    "endOfOwnTurn",
    "startOfOwnTurn",
    "afterKickoffToOpponent",
    "afterInducementsPurchased",
    "beforeKickoffScatter",
    "endOfTurnNotHalf",
    "beforeSetup",
];

/// Payload word: the phase + 1.
pub const PHASE: usize = 0;
pub const HOME_TEAM: usize = 1;
/// `inducement_phase == None`.
pub const NO_PHASE: i16 = 0;

pub const FIELDS: &[Field] = &[
    Field::new("inducementPhase", PHASE, FieldKind::Names(PHASE_NAMES), NO_PHASE),
    Field::flag("homeTeam", HOME_TEAM),
];
pub const UNSET: &[&str] = &["inducementType"];

/// The payload word of an INDUCEMENT_PHASE parameter value.
pub const fn phase_word(v: i32) -> i16 {
    (v + 1) as i16
}

/// `generator/common/inducement.rs` `Inducement::build_sequence` (`InducementParams`):
/// INIT_INDUCEMENT, APOTHECARY (DEFENDER), APOTHECARY (ATTACKER), CATCH_SCATTER_THROW_IN,
/// END_INDUCEMENT. `inducement_phase` is a [`phase`] value.
pub fn inducement(fx: &mut Fx, inducement_phase: i16, home_team: bool, check_forgo: bool) {
    let mut seq = Seq::new();
    seq.add(
        StepId::InitInducement,
        &[(ParamKey::InducementPhase, inducement_phase as i32), (ParamKey::HomeTeam, home_team as i32)],
    );
    seq.add(StepId::Apothecary, &[(ParamKey::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Apothecary, &[(ParamKey::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.add(StepId::EndInducement, &[(ParamKey::CheckForgo, check_forgo as i32)]);
    // A sequence that did not fit must not run as if it were whole.
    if seq.overflow {
        fx.mark_overflow();
    } else {
        fx.push(seq.as_slice());
    }
}

/// What a window offers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Offer {
    /// Inducements with usage SPELL or THROW_ROCK and a use left.
    SpellsAndRocks,
    /// Inducements with usage CHANGE_WEATHER and a use left.
    WeatherMages,
}

/// Whether the team has an inducement of the offer with a use left
/// (`find_useable_inducements`' lists). The inducement set is not part of the position, so
/// there is no answer yet.
fn useable(_pos: &Position, _home_team: bool, _offer: Offer) -> Option<bool> {
    None
}

/// `start` (`execute_step` of a step that was given no command).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[PHASE] == NO_PHASE {
        return Flow::Next;
    }
    let ph = e.p[PHASE] - 1;
    let home_team = e.p[HOME_TEAM] != 0;
    let touchdown_or_end_of_half = check_touchdown(pos, true);
    // `find_useable_inducements`
    let offer = if (ph == phase::END_OF_OWN_TURN || ph == phase::END_OF_OPPONENT_TURN) && !touchdown_or_end_of_half {
        set_turn_mode(pos, TurnMode::BetweenTurns);
        if ph == phase::END_OF_OPPONENT_TURN && home_team != pos.g.home_playing {
            pos.g.home_playing = !pos.g.home_playing;
        }
        Some(Offer::SpellsAndRocks)
    } else if ph == phase::START_OF_OWN_TURN {
        Some(Offer::WeatherMages)
    } else {
        None
    };
    if let Some(offer) = offer {
        match useable(pos, home_team, offer) {
            Some(false) => {}
            // The use-inducement prompt.
            Some(true) => return Flow::Unported,
            // The inducement set is not held.
            None => return Flow::Unported,
        }
    }
    // `leave_step(true)`
    fx.publish(ParamKey::EndInducementPhase, 1);
    fx.publish(ParamKey::HomeTeam, home_team as i32);
    fx.publish(ParamKey::InducementPhase, ph as i32);
    Flow::Next
}

/// `set_parameter`: INDUCEMENT_PHASE and HOME_TEAM, not consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::InducementPhase => e.p[PHASE] = phase_word(p.v),
        ParamKey::HomeTeam => e.p[HOME_TEAM] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::{Coord, Path, FIELD_WIDTH};
    use crate::pstate::{PState, STANDING};

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn step(ph: i16, home: bool) -> Entry {
        let mut e = Entry::new(StepId::InitInducement);
        set_param(&mut e, &Param { key: ParamKey::InducementPhase, v: ph as i32 });
        set_param(&mut e, &Param { key: ParamKey::HomeTeam, v: home as i32 });
        e
    }

    /// step_init_inducement.rs `set_parameter_inducement_phase_accepted`,
    /// `set_parameter_home_team_accepted`; the phase names are `InducementPhase::name`.
    #[test]
    fn the_parameters_are_stored() {
        let e = step(phase::START_OF_OWN_TURN, true);
        assert_eq!((e.p[PHASE], e.p[HOME_TEAM]), (3, 1));
        assert_eq!(PHASE_NAMES[e.p[PHASE] as usize], "startOfOwnTurn");
        assert_eq!(PHASE_NAMES[phase_word(phase::BEFORE_SETUP as i32) as usize], "beforeSetup");
        assert_eq!(PHASE_NAMES[phase_word(phase::END_OF_OPPONENT_TURN as i32) as usize], "endOfOpponentTurn");
        assert_eq!(phase_word(crate::steps::NONE as i32), NO_PHASE);
        assert_eq!(PHASE_NAMES.len(), 9);
    }

    /// step_init_inducement.rs `publishes_end_inducement_phase_true` (BEFORE_SETUP offers
    /// nothing) and the default step, which has no phase and only goes on.
    #[test]
    fn a_phase_without_a_window_leaves_at_once() {
        let mut c = ctx();
        let before = c.pos.g;
        let mut e = step(phase::BEFORE_SETUP, true);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.g, before);
        let mut e = Entry::new(StepId::InitInducement);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
    }

    /// Java `findUseableInducements`: after a touchdown the end-of-turn phases offer nothing
    /// and change neither the turn mode nor the playing team.
    #[test]
    fn a_touchdown_closes_the_end_of_turn_windows() {
        for ph in [phase::END_OF_OWN_TURN, phase::END_OF_OPPONENT_TURN] {
            let mut c = ctx();
            c.pos.board.set_coord(4, Coord::new(FIELD_WIDTH - 1, 3));
            c.pos.board.set_state(4, PState(STANDING));
            c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 3);
            c.pos.g.ball_in_play = true;
            let before = c.pos.g;
            assert_eq!(start(&mut c, &mut step(ph, false), &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.g, before);
        }
    }

    /// The three windows read the inducement set, which is not held. The end-of-turn windows
    /// first set BETWEEN_TURNS, and END_OF_OPPONENT_TURN hands the play to the window's team.
    #[test]
    fn a_window_that_reads_the_inducement_set_is_unported() {
        let mut c = ctx();
        assert_eq!(start(&mut c, &mut step(phase::START_OF_OWN_TURN, true), &mut Fx::new()), Flow::Unported);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut c = ctx();
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OWN_TURN, false), &mut Fx::new()), Flow::Unported);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
        assert!(c.pos.g.home_playing);
        let mut c = ctx();
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OPPONENT_TURN, false), &mut Fx::new()), Flow::Unported);
        assert!(!c.pos.g.home_playing);
    }

    /// generator/common/inducement.rs tests: five steps, INIT_INDUCEMENT first, END_INDUCEMENT
    /// last.
    #[test]
    fn the_inducement_sequence_has_the_engines_shape() {
        let mut fx = Box::new(Fx::new());
        inducement(&mut fx, phase::START_OF_OWN_TURN, true, false);
        let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
        assert_eq!(
            ids,
            [StepId::InitInducement, StepId::Apothecary, StepId::Apothecary, StepId::CatchScatterThrowIn, StepId::EndInducement]
        );
    }
}
