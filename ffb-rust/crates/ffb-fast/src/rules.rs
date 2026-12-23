//! The BB2025 step kinds for the machine (F6.1 onward). A kind is ported when it is listed in
//! [`ported`]; every other kind halts the machine, and the differential runner hands the game
//! back to the existing engine there.
//!
//! Payload layouts (`Entry::p`) are documented at each kind.

use crate::dice::Dice;
use crate::enums::{GameStatus, ParamKey, StepId};
use crate::machine::{Flow, Fx, Param, Recv, Steps};
use crate::stack::Entry;
use crate::state::Position;
use core::marker::PhantomData;

/// What the steps work on.
pub struct Ctx<D: Dice> {
    pub pos: Position,
    pub dice: D,
}

/// A command from a coach. The kinds grow with the ported steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Action {
    pub kind: u8,
    pub a: i16,
    pub b: i16,
}

/// `Action::kind` values.
pub mod act {
    /// `Action::ActivatePlayer` with a choice that declares one action and nothing else:
    /// `a` = the player's slot, `b` = the declared `PlayerAction`.
    pub const ACTIVATE: u8 = 1;
}

pub struct Bb25<D>(PhantomData<D>);

/// `StepGotoLabel` payload: the label, the alternate label (`Label::None` = none), and whether
/// the alternate is used.
pub mod goto_label {
    pub const GOTO: usize = 0;
    pub const ALTERNATE: usize = 1;
    pub const USE_ALTERNATE: usize = 2;

    /// step_goto_label.rs `start`.
    pub fn flow(e: &crate::stack::Entry) -> crate::machine::Flow {
        let alt = e.p[ALTERNATE];
        let none = crate::enums::Label::None as i16;
        let l = if e.p[USE_ALTERNATE] != 0 && alt != none { alt } else { e.p[GOTO] };
        crate::machine::Flow::Goto(crate::enums::Label::from_u8(l as u8))
    }
}

/// The ported step kinds. A kind listed here may still report single paths unported
/// (`Flow::Unported`).
pub const fn ported(step: StepId) -> bool {
    matches!(step, StepId::GotoLabel | StepId::InitSelecting)
}

impl<D: Dice> Steps for Bb25<D> {
    type Ctx = Ctx<D>;
    type Action = Action;

    fn ported(step: StepId) -> bool {
        ported(step)
    }

    fn start(_ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        match e.step {
            // step_goto_label.rs `start`.
            StepId::GotoLabel => goto_label::flow(e),
            _ => Flow::Unported,
        }
    }

    fn command(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match e.step {
            // step_goto_label.rs `handle_command` = `start`.
            StepId::GotoLabel => Self::start(ctx, e, fx),
            StepId::InitSelecting => crate::init_selecting::command(&mut ctx.pos, e, a),
            _ => Flow::Unported,
        }
    }

    fn set_param(_ctx: &mut Ctx<D>, e: &mut Entry, p: &Param) -> Recv {
        match (e.step, p.key) {
            // step_goto_label.rs `set_parameter` / `consumes_parameter`.
            (StepId::GotoLabel, ParamKey::GotoLabel) => {
                e.p[goto_label::GOTO] = p.v as i16;
                Recv::Pass
            }
            (StepId::GotoLabel, ParamKey::AlternateGotoLabel) => {
                e.p[goto_label::ALTERNATE] = p.v as i16;
                Recv::Pass
            }
            (StepId::GotoLabel, ParamKey::UseAlternateLabel) => {
                e.p[goto_label::USE_ALTERNATE] = p.v as i16;
                Recv::Consumed
            }
            (StepId::GotoLabel, _) => Recv::Pass,
            (StepId::InitSelecting, _) => crate::init_selecting::set_param(e, p),
            // An unported kind: which keys it takes is not known here.
            _ => Recv::Unknown,
        }
    }

    fn on_push(_ctx: &mut Ctx<D>, _seq: &[Entry]) {}

    fn finished(ctx: &Ctx<D>) -> bool {
        ctx.pos.g.status == GameStatus::Finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::Label;
    use crate::machine::Param;

    type R = Bb25<SeededDice>;

    fn goto(label: Label, alt: Label) -> Entry {
        Entry::new(StepId::GotoLabel)
            .with(goto_label::GOTO, label as i16)
            .with(goto_label::ALTERNATE, alt as i16)
    }

    fn flow(e: &mut Entry) -> Flow {
        goto_label::flow(e)
    }

    /// Derived from step_goto_label.rs tests: the label is used; the alternate only once
    /// USE_ALTERNATE_LABEL arrived; without an alternate the label stays.
    #[test]
    fn goto_label_uses_the_alternate_only_when_told() {
        let mut e = goto(Label::NEXT, Label::END_SELECTING);
        assert_eq!(flow(&mut e), Flow::Goto(Label::NEXT));
        e.p[goto_label::USE_ALTERNATE] = 1;
        assert_eq!(flow(&mut e), Flow::Goto(Label::END_SELECTING));
        let mut e = goto(Label::NEXT, Label::None);
        e.p[goto_label::USE_ALTERNATE] = 1;
        assert_eq!(flow(&mut e), Flow::Goto(Label::NEXT));
    }

    #[test]
    fn the_ported_kinds_are_listed() {
        assert!(<R as Steps>::ported(StepId::GotoLabel));
        assert!(<R as Steps>::ported(StepId::InitSelecting));
        assert!(!<R as Steps>::ported(StepId::Move));
    }

    /// step_init_selecting.rs `set_parameter`: the label, END_TURN and END_PLAYER_ACTION are
    /// stored, nothing is consumed.
    #[test]
    fn init_selecting_stores_its_parameters() {
        use crate::init_selecting as s;
        let mut e = Entry::new(StepId::InitSelecting);
        for (key, v, at) in [
            (ParamKey::GotoLabelOnEnd, Label::END_SELECTING as i32, s::GOTO_ON_END),
            (ParamKey::EndTurn, 1, s::END_TURN),
            (ParamKey::EndPlayerAction, 1, s::END_PLAYER_ACTION),
        ] {
            assert_eq!(s::set_param(&mut e, &Param { key, v }), Recv::Pass);
            assert_eq!(e.p[at] as i32, v);
        }
        let before = e;
        assert_eq!(s::set_param(&mut e, &Param { key: ParamKey::NrOfDice, v: 3 }), Recv::Pass);
        assert_eq!(e.p, before.p);
    }
}
