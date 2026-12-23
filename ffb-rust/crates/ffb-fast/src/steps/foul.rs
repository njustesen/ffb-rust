//! `StepFoul`: `ffb-engine/src/step/mixed/foul/step_foul.rs` (the class `make_step_for` builds
//! for BB2025).
//!
//! Ported: no defender, the next step; else the foul's injury (`injury::handle_foul`) and the
//! drop-player context of a player that is already down.
//!
//! Besides the engine's parameters the step publishes `ParamKey::FoulDoubles` first: what the
//! referee reads of the dice the fast `Injury` does not keep.
//!
//! Not carried: the foul report, the sound.
//!
//! Unported: a foul with the chainsaw, a foul without an acting player, and what
//! `injury::handle_foul` does not hold (`Scalars::foul_unheld` covers END_TURN of the option
//! CHAINSAW_TURNOVER "allAvBreaks" and the Fouling Frenzy injury type).
//!
//! Payload: the chainsaw flag.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::injury::{handle_foul, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const USING_CHAINSAW: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("usingChainsaw", USING_CHAINSAW)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let defender = ctx.pos.g.defender;
    if defender == NO_SLOT {
        return Flow::Next;
    }
    let fouler = ctx.pos.acting.slot;
    if fouler == NO_SLOT || e.p[USING_CHAINSAW] != 0 {
        return Flow::Unported;
    }
    let Some((injury, doubles)) = handle_foul(ctx, fouler, defender) else { return Flow::Unported };
    fx.publish(ParamKey::FoulDoubles, doubles);
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: false,
        requires_armour_break: false,
        already_dropped: true,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

/// `set_parameter` with `consumes_parameter`: USING_CHAINSAW is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingChainsaw => {
            e.p[USING_CHAINSAW] = (p.v != 0) as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Slot, TEAM_SLOTS};
    use crate::dice::RollKind;
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::{kind, Injury, FOUL_ARMOUR_DOUBLE};
    use crate::pstate::{PState, PRONE, STANDING, STUNNED};
    use crate::state::{stat, Position};

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const FOULER: Slot = 2;
    const VICTIM: Slot = TEAM_SLOTS as Slot + 1;

    fn ctx(rolls: &'static [i32]) -> Ctx<Fixed> {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(STANDING));
        c.pos.board.set_coord(VICTIM, Coord::new(6, 5));
        c.pos.board.set_state(VICTIM, PState(PRONE));
        c.pos.players[VICTIM as usize].stats[stat::AV] = 9;
        c.pos.acting.slot = FOULER;
        c.pos.g.defender = VICTIM;
        c
    }

    /// `set_parameter_using_chainsaw_accepted` (consumed), `unrelated_parameter_rejected`.
    #[test]
    fn the_chainsaw_flag_is_consumed() {
        let mut e = Entry::new(StepId::Foul);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::Foul));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 0 }), Recv::Consumed);
        assert_eq!(e, Entry::new(StepId::Foul));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Consumed);
        let mut c = ctx(&[]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Unported);
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// `drop_player_context_has_correct_defender_id` and the context of Java's four-argument
    /// constructor: already dropped, nothing else.
    #[test]
    fn the_foul_publishes_the_doubles_and_an_already_dropped_context() {
        let mut c = ctx(&[5, 5, 1, 2]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
        let doubles = fx.published(0).unwrap();
        assert_eq!((doubles.key, doubles.v), (ParamKey::FoulDoubles, FOUL_ARMOUR_DOUBLE));
        let p = fx.published(1).unwrap();
        assert_eq!(p.key, ParamKey::DropPlayerContext);
        let context = DropCtx::unpack(p.v).unwrap();
        assert_eq!(
            context.injury,
            Injury {
                defender: VICTIM,
                mode: ApothecaryMode::Defender,
                base: STUNNED,
                armor_broken: true,
                attacker: FOULER,
                request: false,
                kind: kind::FOUL
            }
        );
        assert!(context.already_dropped);
        assert!(!context.end_turn && !context.eligible_for_safe_pair_of_hands && !context.requires_armour_break);
        assert!(fx.published(2).is_none());
        // The fouled player is not touched by the step.
        assert_eq!(c.pos.board.state(VICTIM), Some(PState(PRONE)));
    }

    /// `no_defender_returns_next`.
    #[test]
    fn without_a_defender_the_step_goes_on() {
        let mut c = ctx(&[]);
        c.pos.g.defender = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
        assert!(fx.published(0).is_none());
    }
}
