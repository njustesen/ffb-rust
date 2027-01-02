//! bb2025 `StepEndInducement`: `ffb-engine/src/step/bb2025/inducements/step_end_inducement.rs`.
//!
//! Ported whole: a step without a phase goes on; END_TURN is set by a touchdown; the end-of-turn
//! phases set turn mode REGULAR; then the EndTurn sequence (END_TURN, or the end of the
//! END_OF_OPPONENT_TURN window, which first hands the play over), the Select sequence (the end
//! of the START_OF_OWN_TURN window), or another Inducement sequence (the window goes on).
//!
//! Payload: the phase as discriminant + 1 (0 = none, the engine step's default), the home team,
//! END_TURN, END_INDUCEMENT_PHASE, CHECK_FORGO.

use crate::dice::Dice;
use crate::enums::{ParamKey, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::seqs;
use crate::stack::Entry;
use crate::steps::end_turn::{check_touchdown, set_turn_mode};
use crate::steps::init_inducement::{inducement, phase, phase_word, NO_PHASE, PHASE_NAMES};
use crate::steps::{Field, FieldKind};

/// Payload word: the phase + 1.
pub const PHASE: usize = 0;
pub const HOME_TEAM: usize = 1;
pub const END_TURN: usize = 2;
pub const END_INDUCEMENT_PHASE: usize = 3;
pub const CHECK_FORGO: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::new("inducementPhase", PHASE, FieldKind::Names(PHASE_NAMES), NO_PHASE),
    Field::flag("homeTeam", HOME_TEAM),
    Field::flag("endTurn", END_TURN),
    Field::flag("endInducementPhase", END_INDUCEMENT_PHASE),
    Field::flag("checkForgo", CHECK_FORGO),
];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    if e.p[PHASE] == NO_PHASE {
        return Flow::Next;
    }
    let ph = e.p[PHASE] - 1;
    if check_touchdown(pos, true) {
        e.p[END_TURN] = 1;
    }
    if ph == phase::END_OF_OWN_TURN || ph == phase::END_OF_OPPONENT_TURN {
        set_turn_mode(pos, TurnMode::Regular);
    }
    let check_forgo = e.p[CHECK_FORGO] != 0;
    if e.p[END_TURN] != 0 {
        seqs::end_turn(fx, check_forgo);
        return Flow::Next;
    }
    if e.p[END_INDUCEMENT_PHASE] != 0 {
        if ph == phase::END_OF_OPPONENT_TURN {
            pos.g.home_playing = !pos.g.home_playing;
            seqs::end_turn(fx, check_forgo);
        } else if ph == phase::START_OF_OWN_TURN {
            seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
        }
    } else {
        inducement(fx, ph, e.p[HOME_TEAM] != 0, false);
    }
    Flow::Next
}

/// `set_parameter` and `consumes_parameter`: HOME_TEAM, INDUCEMENT_PHASE, END_INDUCEMENT_PHASE
/// and END_TURN are stored and consumed, CHECK_FORGO is stored.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::HomeTeam => e.p[HOME_TEAM] = p.v as i16,
        ParamKey::InducementPhase => e.p[PHASE] = phase_word(p.v),
        ParamKey::EndInducementPhase => e.p[END_INDUCEMENT_PHASE] = p.v as i16,
        ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
        ParamKey::CheckForgo => {
            e.p[CHECK_FORGO] = p.v as i16;
            return Recv::Pass;
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path, FIELD_WIDTH};
    use crate::pstate::{PState, STANDING};
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn step(ph: i16) -> Entry {
        Entry::new(StepId::EndInducement).with(PHASE, ph + 1)
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Vec<StepId> {
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(c, e, &mut fx), Flow::Next);
        fx.pushed().iter().map(|e| e.step).collect()
    }

    /// step_end_inducement.rs `no_phase_returns_next_immediately`.
    #[test]
    fn no_phase_goes_on_and_pushes_nothing() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::BetweenTurns;
        assert!(run(&mut c, &mut Entry::new(StepId::EndInducement)).is_empty());
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
    }

    /// `end_of_own_turn_sets_regular_mode`, `end_of_opponent_turn_sets_regular_mode`,
    /// `no_end_phase_pushes_inducement_sequence`.
    #[test]
    fn the_end_of_turn_phases_set_regular_mode_and_an_open_window_goes_on() {
        for ph in [phase::END_OF_OWN_TURN, phase::END_OF_OPPONENT_TURN] {
            let mut c = ctx();
            c.pos.g.turn_mode = TurnMode::BetweenTurns;
            let ids = run(&mut c, &mut step(ph));
            assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::BetweenTurns)));
            assert_eq!(ids.len(), 5);
            assert_eq!((ids[0], ids[4]), (StepId::InitInducement, StepId::EndInducement));
        }
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        let ids = run(&mut c, &mut step(phase::BEFORE_SETUP));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Setup);
        assert_eq!(ids[0], StepId::InitInducement);
    }

    /// `end_turn_pushes_end_turn_sequence`, and Java `fEndTurn |= checkTouchdown`.
    #[test]
    fn end_turn_or_a_touchdown_pushes_the_end_turn_sequence() {
        let mut c = ctx();
        let ids = run(&mut c, &mut step(phase::END_OF_OWN_TURN).with(END_TURN, 1));
        assert_eq!((ids[0], *ids.last().unwrap()), (StepId::ForgoneStalling, StepId::EndTurn));
        assert!(c.pos.g.home_playing);
        let mut c = ctx();
        c.pos.board.set_coord(4, Coord::new(FIELD_WIDTH - 1, 3));
        c.pos.board.set_state(4, PState(STANDING));
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 3);
        c.pos.g.ball_in_play = true;
        let mut e = step(phase::START_OF_OWN_TURN).with(END_INDUCEMENT_PHASE, 1);
        let ids = run(&mut c, &mut e);
        assert_eq!(e.p[END_TURN], 1);
        assert_eq!(ids[0], StepId::ForgoneStalling);
    }

    /// `end_of_opponent_turn_with_end_phase_flips_home_playing_and_pushes_end_turn`,
    /// `start_of_own_turn_with_end_phase_pushes_select_sequence` (BB2025: Select only).
    #[test]
    fn the_end_of_a_window_goes_to_the_end_turn_or_the_select_sequence() {
        let mut c = ctx();
        let ids = run(&mut c, &mut step(phase::END_OF_OPPONENT_TURN).with(END_INDUCEMENT_PHASE, 1));
        assert!(!c.pos.g.home_playing);
        assert_eq!(ids[0], StepId::ForgoneStalling);
        let mut c = ctx();
        let ids = run(&mut c, &mut step(phase::START_OF_OWN_TURN).with(END_INDUCEMENT_PHASE, 1));
        assert!(c.pos.g.home_playing);
        assert_eq!((ids[0], *ids.last().unwrap()), (StepId::InitSelecting, StepId::EndSelecting));
        // Any other phase ends with nothing.
        let mut c = ctx();
        assert!(run(&mut c, &mut step(phase::END_OF_OWN_TURN).with(END_INDUCEMENT_PHASE, 1)).is_empty());
        assert!(c.pos.g.home_playing);
    }

    /// `set_parameter_*_accepted` and `consumes_parameter`.
    #[test]
    fn four_parameters_are_consumed_and_check_forgo_is_only_stored() {
        let mut e = Entry::new(StepId::EndInducement);
        for (key, v, at, want) in [
            (ParamKey::HomeTeam, 1, HOME_TEAM, 1),
            (ParamKey::InducementPhase, phase::BEFORE_SETUP as i32, PHASE, 8),
            (ParamKey::EndInducementPhase, 1, END_INDUCEMENT_PHASE, 1),
            (ParamKey::EndTurn, 1, END_TURN, 1),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Consumed);
            assert_eq!(e.p[at], want);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::CheckForgo, v: 1 }), Recv::Pass);
        assert_eq!(e.p[CHECK_FORGO], 1);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::NrOfDice, v: 2 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
