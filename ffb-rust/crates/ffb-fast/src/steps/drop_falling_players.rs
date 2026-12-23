//! bb2025 `StepDropFallingPlayers`: `ffb-engine/src/step/bb2025/shared/step_drop_falling_
//! players.rs`, with the condition of its Saboteur hook
//! (`skill_behaviour/bb2025/saboteur_behaviour.rs`).
//!
//! Ported: nobody falls. Neither the acting player nor the game's defender is FALLING (the
//! defender not HIT_ON_GROUND either): the Saboteur hook does not act, no injury is rolled and
//! nothing is published; the next step.
//!
//! Unported: a falling attacker or defender. Each needs an armour and injury roll
//! (`handle_injury`) and publishes its result as a STEADY_FOOTING_CONTEXT.
//!
//! Payload: the old defender state (`PlayerState` id) and `ball_knocked_loose`. The defender's
//! injury result and the four Saboteur fields are only set on the unported path.

use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::{FALLING, HIT_ON_GROUND};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
pub const BALL_KNOCKED_LOOSE: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::Int, 0), Field::flag("ballKnockedLoose", BALL_KNOCKED_LOOSE)];
pub const UNSET: &[&str] =
    &["injuryResultDefender", "saboteurTriggeredDefender", "usingSaboteurDefender", "saboteurTriggeredAttacker", "usingSaboteurAttacker"];

fn base(pos: &Position, slot: Slot) -> Option<u32> {
    if slot == NO_SLOT {
        return None;
    }
    pos.board.state(slot).map(|s| s.base())
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let pos = &ctx.pos;
    let attacker = base(pos, pos.acting.slot);
    let defender = base(pos, pos.g.defender);
    if attacker == Some(FALLING) || matches!(defender, Some(FALLING) | Some(HIT_ON_GROUND)) {
        return Flow::Unported;
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::BallKnockedLoose => e.p[BALL_KNOCKED_LOOSE] = (p.v != 0) as i16,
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
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    fn game(attacker: u32, defender: u32) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(attacker | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(7, 5));
        pos.board.set_state(DEF, PState(defender | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut Entry::new(StepId::DropFallingPlayers), &mut fx);
        assert_eq!(c.dice.calls, 0);
        assert!(fx.published(0).is_none());
        flow
    }

    /// `no_falling_players_goes_next`; the falls (`defender_falling_rolls_injury`,
    /// `attacker_falling_publishes_end_turn`, the HIT_ON_GROUND defender) are unported.
    #[test]
    fn only_a_block_without_a_fall_is_ported() {
        assert_eq!(run(&mut game(MOVING, STANDING)), Flow::Next);
        assert_eq!(run(&mut game(MOVING, PRONE)), Flow::Next);
        assert_eq!(run(&mut game(FALLING, STANDING)), Flow::Unported);
        assert_eq!(run(&mut game(MOVING, FALLING)), Flow::Unported);
        assert_eq!(run(&mut game(MOVING, HIT_ON_GROUND)), Flow::Unported);
        let mut c = game(MOVING, STANDING);
        c.pos.acting.slot = NO_SLOT;
        c.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
    }

    /// `set_parameter_old_defender_state`, `set_parameter_ball_knocked_loose`.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::DropFallingPlayers);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: 0x101 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BallKnockedLoose, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e.p, [0x101, 1, 0, 0, 0, 0]);
    }
}
