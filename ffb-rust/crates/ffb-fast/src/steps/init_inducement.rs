//! bb2025 `StepInitInducement`: `ffb-engine/src/step/bb2025/inducements/step_init_inducement.rs`,
//! and the generator of its sequence, `ffb-engine/src/step/generator/common/inducement.rs`
//! ([`inducement`]).
//!
//! Ported: a step without a phase; every window that offers nothing: END_INDUCEMENT_PHASE(true),
//! HOME_TEAM and INDUCEMENT_PHASE are published. END_OF_OWN_TURN and END_OF_OPPONENT_TURN
//! without a touchdown first set BETWEEN_TURNS (END_OF_OPPONENT_TURN also hands the play to the
//! window's team) and offer the team's SPELL and THROW_ROCK inducements with a use left;
//! START_OF_OWN_TURN offers its CHANGE_WEATHER inducements with a use left ([`useable`], the
//! `ind::*` bits of the turn data); every other window offers nothing.
//! A window that offers something waits for the use-inducement answer (12-25 inducement round):
//! no type (any command but a use of a type) ends the phase as above; the wizard (usage SPELL)
//! pushes the Wizard sequence ([`crate::steps::wizard::wizard`]), the Weather Mage (usage
//! CHANGE_WEATHER) the step WeatherMage, the rock (usage THROW_ROCK) the Throw a Rock sequence
//! ([`crate::steps::throw_a_rock::throw_a_rock`]), all leaving with END_INDUCEMENT_PHASE(false);
//! a type of none of these usages ends the phase.
//!
//! Payload: the phase as discriminant + 1 (0 = none, the engine step's default), the home team.
//! The chosen type (JSON `inducementType`) is never held: the step leaves in the execution that
//! sets it.

use crate::dice::Dice;
use crate::enums::{ApothecaryMode, ParamKey, StepId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::seq::{emit, Builder, Template};
use crate::stack::Entry;
use crate::state::{ind, Position};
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
    static TEMPLATE: Template = Template::new();
    emit(fx, &TEMPLATE, |seq| inducement_build(seq, inducement_phase as i32, home_team, check_forgo));
}

/// One shape; the first and the last step take the parameters.
pub fn inducement_build(seq: &mut Builder, inducement_phase: i32, home_team: bool, check_forgo: bool) {
    seq.var(
        StepId::InitInducement,
        &[(ParamKey::InducementPhase, inducement_phase), (ParamKey::HomeTeam, home_team as i32)],
    );
    seq.add(StepId::Apothecary, &[(ParamKey::ApothecaryMode, ApothecaryMode::Defender as i32)]);
    seq.add(StepId::Apothecary, &[(ParamKey::ApothecaryMode, ApothecaryMode::Attacker as i32)]);
    seq.add(StepId::CatchScatterThrowIn, &[]);
    seq.var(StepId::EndInducement, &[(ParamKey::CheckForgo, check_forgo as i32)]);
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
/// (`find_useable_inducements`' lists): the `ind::*` bit of the team's turn data.
fn useable(pos: &Position, home_team: bool, offer: Offer) -> bool {
    let bit = match offer {
        Offer::SpellsAndRocks => ind::SPELL_OR_ROCK,
        Offer::WeatherMages => ind::WEATHER,
    };
    pos.turn[!home_team as usize].inducements & bit != 0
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
        // The use-inducement prompt.
        if useable(pos, home_team, offer) {
            // `showDialog(DialogUseInducementParameter(team, useable), false)`.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_INDUCEMENT, false);
            }
            return Flow::Continue;
        }
    }
    leave_step(e, fx, true)
}

/// The inducement type a use-inducement answer names (`act::USE_INDUCEMENT`'s `a`).
pub mod ty {
    /// No type: the decline.
    pub const NONE: i16 = 0;
    /// "wizard", the one type with usage SPELL.
    pub const WIZARD: i16 = 1;
    /// "weatherMage", the one type with usage CHANGE_WEATHER.
    pub const WEATHER_MAGE: i16 = 2;
    /// "throwARock", the one type with usage THROW_ROCK.
    pub const THROW_A_ROCK: i16 = 3;
    /// Any other name: a type of none of the three usages (or no type of the factory).
    pub const OTHER: i16 = 4;
    /// "mortuaryAssistant" and "plagueDoctor", the types with usage REGENERATION (the answer to
    /// `StepApothecary`'s WAIT_FOR_IGOR_USE offer); to `StepInitInducement` they are [`OTHER`].
    pub const MORTUARY_ASSISTANT: i16 = 5;
    pub const PLAGUE_DOCTOR: i16 = 6;
    /// "dwarfenWisdom", the one type with usage RESETUP_D3_PLAYERS (the answer to
    /// `StepDwarfenWisdom`'s dialog); to `StepInitInducement` it is [`OTHER`].
    pub const DWARFEN_WISDOM: i16 = 7;
    /// "bretonnianPastries", the one type with usage KNOCKOUT_RESERVE (the answer to
    /// `StepApothecary`'s pastries offer); to `StepInitInducement` it is [`OTHER`].
    pub const BRETONNIAN_PASTRIES: i16 = 8;

    /// The type of an inducement name.
    pub fn of_name(name: &str) -> i16 {
        match name {
            "wizard" => WIZARD,
            "weatherMage" => WEATHER_MAGE,
            "throwARock" => THROW_A_ROCK,
            "mortuaryAssistant" => MORTUARY_ASSISTANT,
            "plagueDoctor" => PLAGUE_DOCTOR,
            "dwarfenWisdom" => DWARFEN_WISDOM,
            "bretonnianPastries" => BRETONNIAN_PASTRIES,
            _ => OTHER,
        }
    }
}

/// `handle_command`: CLIENT_USE_INDUCEMENT with a type sets it; any other command (no type, an
/// acknowledge, anything else) ends the phase. Then `execute_step`.
pub fn command<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let t = if a.kind == act::USE_INDUCEMENT { a.a } else { ty::NONE };
    if e.p[PHASE] == NO_PHASE {
        return Flow::Next;
    }
    match t {
        ty::NONE | ty::OTHER | ty::MORTUARY_ASSISTANT | ty::PLAGUE_DOCTOR | ty::DWARFEN_WISDOM | ty::BRETONNIAN_PASTRIES => {
            leave_step(e, fx, true)
        }
        ty::WIZARD => {
            // `Wizard.pushSequence(...); leaveStep(false)`
            crate::steps::wizard::wizard(fx);
            leave_step(e, fx, false)
        }
        ty::WEATHER_MAGE => {
            // `getStepStack().push(new StepWeatherMage(gameState)); leaveStep(false)`
            crate::steps::weather_mage::weather_mage(fx);
            leave_step(e, fx, false)
        }
        ty::THROW_A_ROCK => {
            // `ThrowARock.pushSequence(new SequenceParams(gameState, homeTeam)); leaveStep(false)`
            crate::steps::throw_a_rock::throw_a_rock(fx, e.p[HOME_TEAM] != 0);
            leave_step(e, fx, false)
        }
        _ => Flow::Unported,
    }
}

/// `leave_step(end_inducement_phase)`: END_INDUCEMENT_PHASE, HOME_TEAM and INDUCEMENT_PHASE.
fn leave_step(e: &Entry, fx: &mut Fx, end_inducement_phase: bool) -> Flow {
    fx.publish(ParamKey::EndInducementPhase, end_inducement_phase as i32);
    fx.publish(ParamKey::HomeTeam, (e.p[HOME_TEAM] != 0) as i32);
    fx.publish(ParamKey::InducementPhase, (e.p[PHASE] - 1) as i32);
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

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        (0..).map_while(|n| fx.published(n)).map(|p| (p.key, p.v)).collect()
    }

    /// step_init_inducement.rs `start_returns_next_and_publishes_phase`, `publishes_home_team_flag`,
    /// `default_with_set_parameter_publishes_correctly`, `a_used_up_wizard_is_not_offered`: a
    /// window whose team has nothing to use leaves with END_INDUCEMENT_PHASE(true), HOME_TEAM
    /// and INDUCEMENT_PHASE. The end-of-turn windows first set BETWEEN_TURNS, and
    /// END_OF_OPPONENT_TURN hands the play to the window's team. The other team's inducements
    /// and those of the other usage do not open the window.
    #[test]
    fn a_window_that_offers_nothing_runs_to_the_end() {
        let mut c = ctx();
        c.pos.turn[1].inducements = ind::WEATHER | ind::SPELL_OR_ROCK;
        c.pos.turn[0].inducements = ind::SPELL_OR_ROCK;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(phase::START_OF_OWN_TURN, true), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        assert_eq!(
            published(&fx),
            [
                (ParamKey::EndInducementPhase, 1),
                (ParamKey::HomeTeam, 1),
                (ParamKey::InducementPhase, phase::START_OF_OWN_TURN as i32)
            ]
        );
        let mut c = ctx();
        c.pos.turn[0].inducements = ind::WEATHER | ind::SPELL_OR_ROCK;
        c.pos.turn[1].inducements = ind::WEATHER;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OWN_TURN, false), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::BetweenTurns, Some(TurnMode::Regular)));
        assert!(c.pos.g.home_playing);
        assert_eq!(
            published(&fx),
            [
                (ParamKey::EndInducementPhase, 1),
                (ParamKey::HomeTeam, 0),
                (ParamKey::InducementPhase, phase::END_OF_OWN_TURN as i32)
            ]
        );
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OPPONENT_TURN, false), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
        assert!(!c.pos.g.home_playing);
        assert_eq!(published(&fx)[2], (ParamKey::InducementPhase, phase::END_OF_OPPONENT_TURN as i32));
        // the window's team is already playing: no handover
        let mut c = ctx();
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OPPONENT_TURN, true), &mut Fx::new()), Flow::Next);
        assert!(c.pos.g.home_playing);
    }

    /// step_init_inducement.rs `a_weather_mage_is_offered_at_the_start_of_the_turn_and_routes_to_
    /// the_mage_step` (the prompt) and Java `findUseableInducements`: a window that offers
    /// something waits for the use-inducement answer; its state changes are made.
    #[test]
    fn a_window_that_offers_something_waits() {
        let mut c = ctx();
        c.pos.turn[0].inducements = ind::WEATHER;
        assert_eq!(start(&mut c, &mut step(phase::START_OF_OWN_TURN, true), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut c = ctx();
        c.pos.turn[1].inducements = ind::SPELL_OR_ROCK;
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OWN_TURN, false), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
        assert!(c.pos.g.home_playing);
        let mut c = ctx();
        c.pos.turn[1].inducements = ind::SPELL_OR_ROCK;
        assert_eq!(start(&mut c, &mut step(phase::END_OF_OPPONENT_TURN, false), &mut Fx::new()), Flow::Continue);
        assert!(!c.pos.g.home_playing);
        // a window without a look at the set stays closed whatever the team owns
        let mut c = ctx();
        c.pos.turn[0].inducements = ind::WEATHER | ind::SPELL_OR_ROCK;
        assert_eq!(start(&mut c, &mut step(phase::BEFORE_SETUP, true), &mut Fx::new()), Flow::Next);
    }

    /// step_init_inducement.rs `handle_command_sets_end_inducement_phase` (a command without a
    /// type ends the phase), `a_weather_mage_is_offered_at_the_start_of_the_turn_and_routes_to_
    /// the_mage_step` (the mage: its step pushed, END_INDUCEMENT_PHASE false), the wizard (its
    /// sequence pushed), a type of no usage the step routes (the phase ends), the rock (its
    /// sequence pushed).
    #[test]
    fn the_answer_routes_the_chosen_type() {
        let answer = |a: Action| {
            let mut c = ctx();
            c.pos.turn[0].inducements = ind::WEATHER;
            let mut e = step(phase::START_OF_OWN_TURN, true);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            let flow = command(&mut c, &mut e, &a, &mut fx);
            let pushed: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
            (flow, published(&fx), pushed)
        };
        let end = |v| {
            vec![(ParamKey::EndInducementPhase, v), (ParamKey::HomeTeam, 1), (ParamKey::InducementPhase, phase::START_OF_OWN_TURN as i32)]
        };
        for a in [
            Action::new(act::ACKNOWLEDGE, 0, 0),
            Action::new(act::USE_INDUCEMENT, ty::NONE, 0),
            Action::new(act::USE_INDUCEMENT, ty::OTHER, 0),
            Action::new(act::END_TURN, 0, 0),
        ] {
            assert_eq!(answer(a), (Flow::Next, end(1), vec![]));
        }
        assert_eq!(
            answer(Action::new(act::USE_INDUCEMENT, ty::WEATHER_MAGE, 0)),
            (Flow::Next, end(0), vec![StepId::WeatherMage])
        );
        assert_eq!(
            answer(Action::new(act::USE_INDUCEMENT, ty::WIZARD, 0)),
            (Flow::Next, end(0), vec![StepId::Wizard, StepId::CatchScatterThrowIn])
        );
        // `throw_a_rock_type_pushes_throw_a_rock_sequence`: the rock's sequence.
        assert_eq!(
            answer(Action::new(act::USE_INDUCEMENT, ty::THROW_A_ROCK, 0)),
            (Flow::Next, end(0), vec![StepId::ThrowARock, StepId::HandleDropPlayerContext, StepId::PlaceBall])
        );
        assert_eq!((ty::of_name("wizard"), ty::of_name("weatherMage"), ty::of_name("throwARock"), ty::of_name("bribes")), (1, 2, 3, 4));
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
